use crossterm::{event::{self, Event, KeyCode, KeyEventKind, KeyModifiers}, terminal};
use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink};
use std::{fs::File, io::{stdout, BufReader, Write}, time::Duration};

const EXTS: [&str; 6] = ["mp3", "flac", "wav", "ogg", "m4a", "aac"];
const KEYS: &str = "space pause  ←/→ prev/next  ↑/↓ volume  q quit";

// Directory -> its audio files in name order (album track order); file -> itself.
fn expand(path: &str) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(path) else { return vec![path.into()] };
    let mut v: Vec<_> = rd.flatten().map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str())
            .is_some_and(|e| EXTS.contains(&e.to_lowercase().as_str())))
        .map(|p| p.to_string_lossy().into_owned()).collect();
    v.sort();
    v
}

fn open(path: &str) -> Result<Decoder<BufReader<File>>, String> {
    let f = File::open(path).map_err(|e| e.to_string())?;
    Decoder::new(BufReader::new(f)).map_err(|e| e.to_string())
}

// Sink can't rewind, so "previous" = new sink queued from track `from`. Returns (sink, tracks queued).
fn start(h: &OutputStreamHandle, tracks: &[String], from: usize, vol: f32, paused: bool) -> (Sink, usize) {
    let sink = Sink::try_new(h).expect("sink");
    sink.set_volume(vol);
    if paused { sink.pause(); }
    let mut n = 0;
    for src in tracks[from..].iter().filter_map(|p| open(p).ok()) {
        sink.append(src);
        n += 1;
    }
    (sink, n)
}

struct RawMode; // restores the terminal even on panic
impl Drop for RawMode {
    fn drop(&mut self) { terminal::disable_raw_mode().ok(); }
}

fn main() {
    let (_stream, handle) = OutputStream::try_default().expect("no audio output device");
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() { args.push(".".into()); } // no args: play the current directory
    let mut tracks: Vec<String> = args.iter().flat_map(|a| expand(a)).collect();
    tracks.retain(|p| open(p).map_err(|e| eprintln!("{p}: {e}")).is_ok());
    if tracks.is_empty() { eprintln!("no playable audio files"); std::process::exit(1); }

    terminal::enable_raw_mode().expect("raw mode");
    let _raw = RawMode;
    let mut out = stdout();
    let mut vol = 100i32;
    let mut base = 0; // base = first track in the sink
    let (mut sink, mut queued) = start(&handle, &tracks, 0, 1.0, false);
    while !sink.empty() {
        let i = base + queued.saturating_sub(sink.len());
        let icon = if sink.is_paused() { "⏸" } else { "▶" };
        let name = std::path::Path::new(&tracks[i]).file_name().unwrap().to_string_lossy();
        write!(out, "\r\x1b[2K◉ {icon} {}/{} {name}  vol {vol}%   [{KEYS}]", i + 1, tracks.len()).ok();
        out.flush().ok();
        // poll timeout doubles as the refresh tick, so the track name updates when a song ends
        if !event::poll(Duration::from_millis(250)).unwrap_or(false) { continue; }
        let Ok(Event::Key(k)) = event::read() else { continue };
        if k.kind != KeyEventKind::Press { continue; }
        let paused = sink.is_paused();
        let mut jump = None;
        match k.code {
            KeyCode::Char(' ') => if paused { sink.play() } else { sink.pause() },
            KeyCode::Right | KeyCode::Char('n') => jump = Some(i + 1),
            KeyCode::Left | KeyCode::Char('p') => jump = Some(i.saturating_sub(1)), // first track: restart it
            KeyCode::Up | KeyCode::Char('+') | KeyCode::Char('=') => { vol = (vol + 10).min(200); sink.set_volume(vol as f32 / 100.0) }
            KeyCode::Down | KeyCode::Char('-') => { vol = (vol - 10).max(0); sink.set_volume(vol as f32 / 100.0) }
            KeyCode::Char('q') | KeyCode::Esc => break,
            KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => break, // raw mode eats SIGINT
            _ => {}
        }
        if let Some(t) = jump {
            if t >= tracks.len() { break; } // next on the last track ends the album
            (sink, queued) = start(&handle, &tracks, t, vol as f32 / 100.0, paused);
            base = t;
        }
    }
    write!(out, "\r\x1b[2K").ok();
}
