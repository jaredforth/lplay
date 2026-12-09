use crossterm::{event::{self, Event, KeyCode, KeyEventKind, KeyModifiers}, terminal};
use rodio::{Decoder, OutputStream, Sink};
use std::{fs::File, io::{stdout, BufReader, Write}, time::Duration};

const EXTS: [&str; 6] = ["mp3", "flac", "wav", "ogg", "m4a", "aac"];
const KEYS: &str = "space pause  n next  +/- volume  q quit";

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

// names mirrors the sink queue: current track = names[names.len() - sink.len()].
fn add(sink: &Sink, names: &mut Vec<String>, path: &str) {
    let r = File::open(path).map_err(|e| e.to_string())
        .and_then(|f| Decoder::new(BufReader::new(f)).map_err(|e| e.to_string()));
    match r {
        Ok(src) => {
            sink.append(src);
            names.push(std::path::Path::new(path).file_name().map_or(path.into(), |n| n.to_string_lossy().into_owned()));
        }
        Err(e) => eprintln!("{path}: {e}"),
    }
}

struct RawMode; // restores the terminal even on panic
impl Drop for RawMode {
    fn drop(&mut self) { terminal::disable_raw_mode().ok(); }
}

fn main() {
    let (_stream, handle) = OutputStream::try_default().expect("no audio output device");
    let sink = Sink::try_new(&handle).expect("sink");
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() { args.push(".".into()); } // no args: play the current directory
    let mut names = Vec::new();
    for f in args.iter().flat_map(|a| expand(a)) {
        add(&sink, &mut names, &f);
    }
    if names.is_empty() { eprintln!("no playable audio files"); std::process::exit(1); }

    terminal::enable_raw_mode().expect("raw mode");
    let _raw = RawMode;
    let mut out = stdout();
    let mut vol = 100i32;
    while !sink.empty() {
        let i = names.len() - sink.len();
        let paused = if sink.is_paused() { "⏸" } else { "▶" };
        write!(out, "\r\x1b[2K◉ {paused} {}/{} {}  vol {vol}%   [{KEYS}]", i + 1, names.len(), names[i]).ok();
        out.flush().ok();
        // poll timeout doubles as the refresh tick, so the track name updates when a song ends
        if !event::poll(Duration::from_millis(250)).unwrap_or(false) { continue; }
        let Ok(Event::Key(k)) = event::read() else { continue };
        if k.kind != KeyEventKind::Press { continue; }
        match k.code {
            KeyCode::Char(' ') => if sink.is_paused() { sink.play() } else { sink.pause() },
            KeyCode::Char('n') | KeyCode::Right => sink.skip_one(),
            KeyCode::Char('+') | KeyCode::Char('=') | KeyCode::Up => { vol = (vol + 10).min(200); sink.set_volume(vol as f32 / 100.0) }
            KeyCode::Char('-') | KeyCode::Down => { vol = (vol - 10).max(0); sink.set_volume(vol as f32 / 100.0) }
            KeyCode::Char('q') | KeyCode::Esc => break,
            KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => break, // raw mode eats SIGINT
            _ => {}
        }
    }
    write!(out, "\r\x1b[2K").ok();
}
