use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use rodio::{Decoder, Sink};
use std::{fs::File, io::BufReader, path::Path};

pub const EXTS: [&str; 6] = ["mp3", "flac", "wav", "ogg", "m4a", "aac"];
pub const KEYS: &str = "space pause  ←/→ prev/next  ↑/↓ volume  q quit";

/// Printed once at startup, above the status line.
pub const LOGO: &str = r#"
       _.-"""""-._
     .'   _.-"-._  '.
    /    /  .-.  \   \
   |    |  ( o )  |   |     lplay
    \    \  '-'  /   /
     '.   '-._.-'  .'
       '-._____.-'
"#;

/// Directory -> its audio files in name order (album track order); file -> itself.
pub fn expand(path: &str) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(path) else { return vec![path.into()] };
    let mut v: Vec<_> = rd.flatten().map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str())
            .is_some_and(|e| EXTS.contains(&e.to_lowercase().as_str())))
        .map(|p| p.to_string_lossy().into_owned()).collect();
    v.sort();
    v
}

pub fn open(path: &str) -> Result<Decoder<BufReader<File>>, String> {
    let f = File::open(path).map_err(|e| e.to_string())?;
    Decoder::new(BufReader::new(f)).map_err(|e| e.to_string())
}

/// Expand args and keep only files that decode, reporting the rest on stderr.
pub fn playable(args: &[String]) -> Vec<String> {
    let mut v: Vec<String> = args.iter().flat_map(|a| expand(a)).collect();
    v.retain(|p| open(p).map_err(|e| eprintln!("{p}: {e}")).is_ok());
    v
}

#[derive(Debug, PartialEq)]
pub enum Action { Toggle, Jump(i32), Vol(i32), Quit, None }

pub fn action(k: KeyEvent) -> Action {
    if k.kind != KeyEventKind::Press { return Action::None; }
    match k.code {
        KeyCode::Char(' ') => Action::Toggle,
        KeyCode::Right | KeyCode::Char('n') => Action::Jump(1),
        KeyCode::Left | KeyCode::Char('p') => Action::Jump(-1), // first track: restarts it
        KeyCode::Up | KeyCode::Char('+') | KeyCode::Char('=') => Action::Vol(10),
        KeyCode::Down | KeyCode::Char('-') => Action::Vol(-10),
        KeyCode::Char('q') | KeyCode::Esc => Action::Quit,
        KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => Action::Quit, // raw mode eats SIGINT
        _ => Action::None,
    }
}

/// Sink can't rewind, so "previous" = fresh sink queued from track `from`. Returns tracks queued.
fn fill(sink: &Sink, tracks: &[String], from: usize) -> usize {
    let mut n = 0;
    for src in tracks[from..].iter().filter_map(|p| open(p).ok()) {
        sink.append(src);
        n += 1;
    }
    n
}

/// Index of the playing track: `base` is the first track in the sink, `queued` how many were
/// appended, `remaining` how many are left. Clamped so a finished queue can't run off the end.
fn current(base: usize, queued: usize, remaining: usize, len: usize) -> usize {
    (base + queued.saturating_sub(remaining)).min(len - 1)
}

pub struct Player {
    tracks: Vec<String>,
    sink: Sink,
    base: usize,
    queued: usize,
    vol: i32, // percent
}

impl Player {
    pub fn new(tracks: Vec<String>, sink: Sink) -> Self {
        let queued = fill(&sink, &tracks, 0);
        Player { tracks, sink, base: 0, queued, vol: 100 }
    }

    pub fn done(&self) -> bool { self.sink.empty() }

    pub fn line(&self) -> String {
        let i = current(self.base, self.queued, self.sink.len(), self.tracks.len());
        let icon = if self.sink.is_paused() { "⏸" } else { "▶" };
        let p = &self.tracks[i];
        let name = Path::new(p).file_name().map_or(p.as_str().into(), |n| n.to_string_lossy());
        format!("◉ {icon} {}/{} {name}  vol {}%   [{KEYS}]", i + 1, self.tracks.len(), self.vol)
    }

    /// Returns false when the player should quit. `new_sink` is only called on a track jump.
    pub fn apply(&mut self, a: Action, new_sink: impl FnOnce() -> Sink) -> bool {
        match a {
            Action::Toggle => if self.sink.is_paused() { self.sink.play() } else { self.sink.pause() },
            Action::Vol(d) => {
                self.vol = (self.vol + d).clamp(0, 200);
                self.sink.set_volume(self.vol as f32 / 100.0);
            }
            Action::Jump(d) => {
                let i = current(self.base, self.queued, self.sink.len(), self.tracks.len());
                let t = (i as i32 + d).max(0) as usize;
                if t >= self.tracks.len() { return false; } // next on the last track ends the album
                let paused = self.sink.is_paused();
                self.sink = new_sink();
                self.sink.set_volume(self.vol as f32 / 100.0);
                if paused { self.sink.pause(); }
                self.queued = fill(&self.sink, &self.tracks, t);
                self.base = t;
            }
            Action::Quit => return false,
            Action::None => {}
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyEventState;

    /// Fresh temp dir holding `n` tiny valid wavs named 01.wav, 02.wav, ...
    fn album(name: &str, n: usize) -> (std::path::PathBuf, Vec<String>) {
        let dir = std::env::temp_dir().join(format!("lplay-test-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        let tracks = (1..=n).map(|i| {
            let p = dir.join(format!("{i:02}.wav"));
            wav(&p);
            p.to_string_lossy().into_owned()
        }).collect();
        (dir, tracks)
    }

    fn wav(path: &Path) {
        let data = [0u8; 200]; // 100 silent 16-bit samples
        let mut b = Vec::new();
        b.extend(b"RIFF");
        b.extend((36 + data.len() as u32).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        b.extend(1u16.to_le_bytes()); // PCM
        b.extend(1u16.to_le_bytes()); // mono
        b.extend(8000u32.to_le_bytes());
        b.extend(16000u32.to_le_bytes());
        b.extend(2u16.to_le_bytes());
        b.extend(16u16.to_le_bytes());
        b.extend(b"data");
        b.extend((data.len() as u32).to_le_bytes());
        b.extend(data);
        std::fs::write(path, b).unwrap();
    }

    fn idle() -> Sink { Sink::new_idle().0 }

    fn key(code: KeyCode, modifiers: KeyModifiers, kind: KeyEventKind) -> KeyEvent {
        KeyEvent { code, modifiers, kind, state: KeyEventState::NONE }
    }
    fn press(code: KeyCode) -> KeyEvent { key(code, KeyModifiers::NONE, KeyEventKind::Press) }

    #[test]
    fn expand_sorts_and_filters_directory() {
        let (dir, _) = album("expand", 0);
        for f in ["b.wav", "a.FLAC", "c.txt", "noext"] { std::fs::write(dir.join(f), "").unwrap(); }
        std::fs::create_dir(dir.join("sub.wav")).unwrap();
        let got: Vec<_> = expand(dir.to_str().unwrap()).iter()
            .map(|p| Path::new(p).file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(got, ["a.FLAC", "b.wav", "sub.wav"]); // extension filter only; sub.wav fails later in playable
        assert_eq!(expand("/no/such/file.mp3"), ["/no/such/file.mp3"]);
        let file = dir.join("b.wav");
        assert_eq!(expand(file.to_str().unwrap()), [file.to_string_lossy()]);
    }

    #[test]
    fn open_accepts_wav_rejects_missing_and_garbage() {
        let (dir, tracks) = album("open", 1);
        assert!(open(&tracks[0]).is_ok());
        assert!(open("/no/such/file.wav").is_err());
        let bad = dir.join("bad.wav");
        std::fs::write(&bad, "not audio").unwrap();
        assert!(open(bad.to_str().unwrap()).is_err());
    }

    #[test]
    fn playable_drops_undecodable_files() {
        let (dir, tracks) = album("playable", 2);
        std::fs::write(dir.join("03.wav"), "not audio").unwrap();
        assert_eq!(playable(&[dir.to_string_lossy().into_owned()]), tracks);
        assert!(playable(&["/no/such/dir/x.wav".to_string()]).is_empty());
    }

    #[test]
    fn keys_map_to_actions() {
        let cases = [
            (KeyCode::Char(' '), Action::Toggle),
            (KeyCode::Right, Action::Jump(1)), (KeyCode::Char('n'), Action::Jump(1)),
            (KeyCode::Left, Action::Jump(-1)), (KeyCode::Char('p'), Action::Jump(-1)),
            (KeyCode::Up, Action::Vol(10)), (KeyCode::Char('+'), Action::Vol(10)), (KeyCode::Char('='), Action::Vol(10)),
            (KeyCode::Down, Action::Vol(-10)), (KeyCode::Char('-'), Action::Vol(-10)),
            (KeyCode::Char('q'), Action::Quit), (KeyCode::Esc, Action::Quit),
            (KeyCode::Char('c'), Action::None), (KeyCode::Char('x'), Action::None),
        ];
        for (code, want) in cases { assert_eq!(action(press(code)), want, "{code:?}"); }
        assert_eq!(action(key(KeyCode::Char('c'), KeyModifiers::CONTROL, KeyEventKind::Press)), Action::Quit);
        assert_eq!(action(key(KeyCode::Char('q'), KeyModifiers::NONE, KeyEventKind::Release)), Action::None);
    }

    #[test]
    fn current_track_index() {
        assert_eq!(current(0, 3, 3, 3), 0); // nothing played yet
        assert_eq!(current(0, 3, 2, 3), 1);
        assert_eq!(current(1, 2, 1, 3), 2); // jumped to track 1, then one finished
        assert_eq!(current(0, 3, 0, 3), 2); // queue drained: clamp to last track
        assert_eq!(current(0, 0, 5, 1), 0); // more remaining than queued: saturate
    }

    #[test]
    fn player_shows_track_and_navigates() {
        let (_d, tracks) = album("nav", 3);
        let mut p = Player::new(tracks, idle());
        assert!(!p.done());
        assert!(p.line().starts_with("◉ ▶ 1/3 01.wav  vol 100%"));
        assert!(p.apply(Action::Jump(1), idle));
        assert!(p.line().contains("2/3 02.wav"));
        assert!(p.apply(Action::Jump(1), idle));
        assert!(p.line().contains("3/3 03.wav"));
        assert!(p.apply(Action::Jump(-1), idle));
        assert!(p.line().contains("2/3"));
        assert!(p.apply(Action::Jump(-5), idle)); // clamps to the first track
        assert!(p.line().contains("1/3"));
        assert!(p.apply(Action::Jump(-1), idle)); // first track: restart
        assert!(p.line().contains("1/3"));
        assert!(p.apply(Action::Jump(2), idle));
        assert!(!p.apply(Action::Jump(1), idle)); // ends the album
    }

    #[test]
    fn pause_and_volume_survive_a_jump() {
        let (_d, tracks) = album("state", 2);
        let mut p = Player::new(tracks, idle());
        assert!(p.apply(Action::Toggle, idle));
        assert!(p.line().contains("⏸"));
        assert!(p.apply(Action::Vol(-30), idle));
        assert!(p.apply(Action::Jump(1), idle));
        assert!(p.sink.is_paused());
        assert!((p.sink.volume() - 0.7).abs() < 1e-6);
        assert!(p.line().contains("⏸ 2/2 02.wav  vol 70%"));
        assert!(p.apply(Action::Toggle, idle));
        assert!(!p.sink.is_paused());
        assert!(!p.line().contains("⏸"));
    }

    #[test]
    fn volume_is_clamped() {
        let (_d, tracks) = album("vol", 1);
        let mut p = Player::new(tracks, idle());
        for _ in 0..30 { p.apply(Action::Vol(10), idle); }
        assert!(p.line().contains("vol 200%"));
        for _ in 0..30 { p.apply(Action::Vol(-10), idle); }
        assert!(p.line().contains("vol 0%"));
    }

    #[test]
    fn quit_and_none() {
        let (_d, tracks) = album("quit", 1);
        let mut p = Player::new(tracks, idle());
        assert!(!p.apply(Action::Quit, idle));
        assert!(p.apply(Action::None, idle));
    }

    #[test]
    fn fill_skips_files_that_vanished() {
        let (_d, mut tracks) = album("vanish", 1);
        tracks.push("/no/such/track.wav".into());
        let p = Player::new(tracks, idle());
        assert_eq!(p.queued, 1);
    }

    #[test]
    fn empty_queue_is_done() {
        assert!(Player::new(vec![], idle()).done());
    }

    #[test]
    fn line_falls_back_to_full_path_without_file_name() {
        let (_d, mut tracks) = album("name", 1);
        tracks[0] = "/".into(); // no file_name; fill skips it (not a file) but line() must not panic
        let p = Player::new(tracks, idle());
        assert!(p.line().contains("1/1 /"));
    }
}
