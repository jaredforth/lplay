use rodio::{Decoder, OutputStream, Sink};
use std::{fs::File, io::{self, BufRead, BufReader, Write}};

const HELP: &str = "play <file>  add <file>  pause  resume  stop  skip  vol <0-200>  status  quit";

fn add(sink: &Sink, path: &str) {
    let r = File::open(path).map_err(|e| e.to_string())
        .and_then(|f| Decoder::new(BufReader::new(f)).map_err(|e| e.to_string()));
    match r {
        Ok(src) => sink.append(src),
        Err(e) => eprintln!("{path}: {e}"),
    }
}

fn main() {
    let (_stream, handle) = OutputStream::try_default().expect("no audio output device");
    let sink = Sink::try_new(&handle).expect("sink");
    for p in std::env::args().skip(1) {
        add(&sink, &p);
    }
    println!("{HELP}");
    let stdin = io::stdin();
    loop {
        print!("> ");
        io::stdout().flush().ok();
        let mut line = String::new();
        if stdin.lock().read_line(&mut line).unwrap_or(0) == 0 {
            break; // EOF
        }
        let line = line.trim();
        let (cmd, arg) = line.split_once(' ').unwrap_or((line, ""));
        let arg = arg.trim().trim_matches(|c| c == '"' || c == '\'');
        match cmd {
            "play" => { sink.clear(); add(&sink, arg); sink.play(); }
            "add" => add(&sink, arg),
            "pause" => sink.pause(),
            "resume" => sink.play(),
            "stop" => sink.clear(),
            "skip" => sink.skip_one(),
            "vol" => match arg.parse::<f32>() {
                Ok(v) => sink.set_volume(v.clamp(0.0, 200.0) / 100.0),
                Err(_) => eprintln!("vol <0-200>"),
            },
            "status" => println!(
                "{} queued, {}, vol {:.0}",
                sink.len(),
                if sink.is_paused() { "paused" } else if sink.empty() { "idle" } else { "playing" },
                sink.volume() * 100.0
            ),
            "quit" | "q" | "exit" => break,
            "" => {}
            _ => println!("{HELP}"),
        }
    }
}
