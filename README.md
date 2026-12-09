<p align="center"><img src="logo.svg" alt="lplay" width="128"></p>

# lplay

A minimal, hotkey-driven audio player for the terminal. `cd` into an album, run `lplay`, and listen.

[![ci](https://github.com/jaredforth/lplay/actions/workflows/ci.yml/badge.svg)](https://github.com/jaredforth/lplay/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/lplay)](https://crates.io/crates/lplay)
[![coverage](https://img.shields.io/badge/coverage-100%25-brightgreen)](.github/workflows/ci.yml)
[![license](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](#license)

```
$ cd ~/Music/Kind\ of\ Blue
$ lplay

   _.-""-._
  / .-""-. \
 |  | () |  |   lplay
  \ '-..-' /
   '-.__.-'

◉ ▶ 2/5 02 Freddie Freeloader.flac  vol 100%   [space pause  ←/→ prev/next  ↑/↓ volume  q quit]
```

## Features

- **Zero setup.** Run it in a directory and the whole album is queued in filename order.
- **One line of UI.** Current track, position in the album, play state and volume, updated live.
- **Hotkeys only.** No commands to type, nothing to learn beyond the five keys below.
- **Common formats.** mp3, flac, wav, ogg, m4a and aac, decoded with [rodio](https://crates.io/crates/rodio).
- **Small.** Two source files and two dependencies (`rodio`, `crossterm`).

## Install

From [crates.io](https://crates.io/crates/lplay) (needs a recent stable Rust toolchain):

```
cargo install lplay
```

Or from source:

```
git clone https://github.com/jaredforth/lplay
cd lplay
cargo install --path .
```

On Linux, install the ALSA headers first (`sudo apt install libasound2-dev` on Debian and Ubuntu).

## Usage

```
lplay                       # play the audio files in the current directory
lplay album/                # play a directory
lplay a.flac b.mp3 album/   # mix files and directories
```

Directories are not searched recursively, so for a multi-disc album pass each disc folder. Files that can't be decoded are reported on stderr and skipped. `lplay` exits when the last track ends.

### Keys

| Key | Action |
|---|---|
| `space` | pause / resume |
| `→` or `n` | next track (on the last track, ends the album) |
| `←` or `p` | previous track (on the first track, restarts it) |
| `↑` / `↓` or `+` / `-` | volume in steps of 10%, from 0% to 200% |
| `q`, `Esc` or `Ctrl-C` | quit |

Pause state and volume are kept when you change tracks.

## How it works

`src/lib.rs` holds all the logic: finding files, mapping keys to actions, and the `Player` that tracks the queue. `src/main.rs` is a thin shell that opens the audio device, puts the terminal in raw mode and runs the event loop.

`rodio` sinks can't rewind, so going back builds a fresh sink queued from the previous track. The current track is worked out from how many tracks are left in the sink.

## Development

```
cargo test
cargo llvm-cov --ignore-filename-regex 'main\.rs' --fail-under-lines 100
```

CI runs the coverage command and fails below 100% line coverage of `lib.rs`. `main.rs` is excluded because it needs a real audio device and terminal.

## Not included

Seeking, shuffle, repeat, playlists, recursive directory scanning and metadata (tags, cover art) are left out on purpose. It plays an album, in order.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.
