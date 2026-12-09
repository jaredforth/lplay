//! Thin terminal shell: audio device, raw mode, event loop. All logic lives in lib.rs (tested).
use crossterm::{event::{self, Event}, terminal};
use lplay::{action, playable, Player, LOGO};
use rodio::{OutputStream, Sink};
use std::{io::{stdout, Write}, time::Duration};

struct RawMode; // restores the terminal even on panic
impl Drop for RawMode {
    fn drop(&mut self) { terminal::disable_raw_mode().ok(); }
}

fn main() {
    let (_stream, handle) = OutputStream::try_default().expect("no audio output device");
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() { args.push(".".into()); } // no args: play the current directory
    let tracks = playable(&args);
    if tracks.is_empty() { eprintln!("no playable audio files"); std::process::exit(1); }

    print!("{LOGO}\n"); // before raw mode, so plain \n still returns the carriage
    terminal::enable_raw_mode().expect("raw mode");
    let _raw = RawMode;
    let new_sink = || Sink::try_new(&handle).expect("sink");
    let mut player = Player::new(tracks, new_sink());
    let mut out = stdout();
    while !player.done() {
        write!(out, "\r\x1b[2K{}", player.line()).ok();
        out.flush().ok();
        // poll timeout doubles as the refresh tick, so the track name updates when a song ends
        if !event::poll(Duration::from_millis(250)).unwrap_or(false) { continue; }
        let Ok(Event::Key(k)) = event::read() else { continue };
        if !player.apply(action(k), new_sink) { break; }
    }
    write!(out, "\r\x1b[2K").ok();
}
