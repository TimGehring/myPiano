# myPiano

[![CI](https://github.com/TimGehring/myPiano/actions/workflows/ci.yml/badge.svg)](https://github.com/TimGehring/myPiano/actions/workflows/ci.yml)

A falling-notes piano practice app for macOS and iPad: notes from a MIDI song fall onto a keyboard, you pick which voices to see and hear, slow the song down and loop the hard parts. Note and chord names are shown along the way.

**Why:** I wanted to build something with Rust and the new Rune UI toolkit, and combined it with music. I play piano but can't read sheet music, so I mostly learn from falling-notes videos on YouTube. myPiano is my own take on that, and a way to learn how MIDI files, audio timing and synthesis actually work.

![Demo: the bundled test song playing, notes fall onto the keyboard](docs/media/demo.gif)

![myPiano with the bundled test song: falling notes with names, wait mode with a connected MIDI keyboard](docs/media/screenshot.png)

The UI is in English or German and follows the system language; it can be switched in the **Aa** menu. Note names follow the UI language by default (German: H instead of B) and can be set separately.

## Features

- English and German UI, switchable without a restart
- Opens standard MIDI files (format 0 and 1) and shows them as falling notes over a piano keyboard
- Voices instead of tracks: show or hide each voice and mute it separately, with a volume per voice
- Split hands: tracks named for the left and right hand are used as they are, otherwise one piano part is split automatically. Split points can be corrected per section and per note
- Practice one hand while the app plays the other
- Tempo from slow to full speed, loop over bars, count-in, speed trainer (raises the tempo each loop pass)
- Note names, chord detection and key estimation, spelled to match the key
- MIDI keyboard input (hot-plug) with a wait mode that pauses until you play the right notes
- Sound from a SoundFont (`rustysynth`), or an external MIDI device as the sound source
- Per-song settings are remembered in a local library

## Status

Pre-release, personal project. Built on [Rune](https://github.com/anomalyco/rune), a pre-release Rust UI toolkit. Rune is pinned to a specific `dev` revision in `Cargo.toml` and updated every week or two. Expect rough edges.

| Platform | State |
| --- | --- |
| macOS | main platform |
| iPad | runs on a real device (release build). You sign it with your own Apple account |
| Windows | **experimental**: builds and passes CI, not yet tested on a real PC |

## Build on macOS

Requirements: Rust via [rustup](https://rustup.rs). The toolchain is pinned in `rust-toolchain.toml` and installed automatically.

```sh
cargo run                    # start the app (debug)
cargo run -- --song my.mid   # open a song directly
```

To get an app bundle in `~/Applications`:

```sh
# rune-cli at the same revision as the rune dependency in Cargo.toml
cargo install --git https://github.com/anomalyco/rune --rev <rev from Cargo.toml> rune-cli --locked
scripts/install.sh           # builds with `rune bundle`, asks before changing anything outside the repo
```

The bundle is signed ad-hoc and not notarized. That is fine for a build on your own Mac.

## SoundFont

myPiano ships no SoundFont. You need a General MIDI SoundFont (`.sf2`), for example [GeneralUser GS](https://github.com/mrbumpy409/GeneralUser-GS) (own license, about 31 MB, good piano), which was used during development.

Add it in the app ("SoundFont hinzufügen…") or put it into the `soundfonts` folder next to the library:

- macOS: `~/Library/Application Support/myPiano/soundfonts`
- Windows: `%APPDATA%\myPiano\soundfonts`
- iPad: `Documents/SoundFonts` (Files app)

Without a SoundFont the app runs silently and shows a hint. As an alternative, pick an external MIDI device (digital piano, sound module) as the sound source.

## iPad (with your own Apple account)

Requirements: Xcode signed in with an Apple ID, `rustup target add aarch64-apple-ios`, and an iPad connected via USB, trusted, with Developer Mode on. A free Personal Team works; its profiles expire after 7 days.

```sh
cp scripts/ios-device.local.sh.example scripts/ios-device.local.sh   # git-ignored
# set MYPIANO_BUNDLE_ID (required, must be your own, e.g. com.example.mypiano.dev)
# MYPIANO_TEAM and MYPIANO_DEVICE are optional: detected from your signing certificate
# and the paired iPad if left out. Environment variables take precedence over the file.

scripts/ios-device.sh --dry-run   # show team, device, profile and commands, change nothing
scripts/ios-device.sh             # get/renew the profile, build release, install, launch
```

Run it again before the profile expires. If the profile has less than 24 hours left, the script gets a new one (`--renew` forces it). The first time, trust the developer app on the iPad: Settings › General › VPN & Device Management.

**Simulator** (no Apple account needed): `rustup target add aarch64-apple-ios-sim`, then `scripts/ios-sim.sh`.

## Windows (experimental)

`scripts/install.ps1` builds a portable folder with `rune bundle` and installs it into your user profile. CI builds and tests on Windows, but the app has not been checked on a real Windows PC yet. See `docs/windows-port.md`.

## Tests

```sh
cargo test                                  # core logic and headless UI tests
cargo clippy --workspace --all-targets
MYPIANO_PRIVATE_MIDI=1 cargo test           # also runs the tests that need private MIDI files
```

Some tests use copyrighted MIDI files that are not in the repository. Without `MYPIANO_PRIVATE_MIDI=1` they are reported as `ignored`.

Headless screenshots: `cargo run -- --snap target/roll.png --scene later` (debug builds). The demo GIF above is rendered the same way, without a screen recording: `scripts/demo-gif.sh`.

## Architecture

- **Two crates:** `crates/mypiano-core` holds the domain logic (MIDI import, timeline, playback, hands, theory, library model). It depends only on `std`, `midly`, `rtrb` and `triple_buffer`: no UI, no audio or MIDI devices, no file access. The app crate (root) holds UI (`src/ui`, `src/app`) and adapters for devices and files (`src/adapters`).
- **Ports & adapters:** the core defines ports (`mypiano_core::ports`), the app plugs in cpal, rustysynth, midir and the library file.
- **Audio output is the master clock:** the song position comes from the samples actually played, and the graphics follow the sound. The audio thread is lock-free (`rtrb` for commands, `triple_buffer` for the clock).

Details are in [`docs/`](docs/): [architecture](docs/architecture.md), [roadmap](docs/roadmap.md), [decisions (ADRs)](docs/decisions/) and Rune notes. **Docs and code comments are in German**; identifiers are in English. The folder can be opened as an Obsidian vault.

## Performance

Measured on a MacBook Pro: release build, Rune `af49a22`, a full multi-track song with all voices audible and GeneralUser GS, 3 runs (27 Dec 2026). Method, budgets and all values are in [docs/performance.md](docs/performance.md).

| Metric | Measured | Budget |
| --- | --- | --- |
| Start to first frame p95 (start screen · with a song) | 105 ms · 97 ms | < 500 ms |
| Frame rate while playing | 60 fps in every run (deliberately capped at 60) | – |
| Frame time p95 (UI-thread CPU time per frame) | 3.10 ms | < 4 ms |
| CPU at rest (paused, window open, sound on), median | 0.13 % of one core | < 1 % |

Slow starts (about 700 ms in some runs) came from creating the CoreMIDI client before the first frame; the MIDI keyboard watcher now starts right after it.

## How it was built

I designed the architecture, wrote the specs and made the decisions. They are recorded as ADRs in [`docs/decisions/`](docs/decisions/) and in the roadmap. The implementation was done with [Claude Code](https://claude.com/claude-code), working from those docs. [`CLAUDE.md`](CLAUDE.md) holds the working rules it follows: core rule, conventions, how to check work, Rune update procedure.

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option. Third-party material (fonts embedded in the binary, SoundFonts, dependencies) is listed in [THIRD-PARTY.md](THIRD-PARTY.md).

This is a personal project: issues are welcome; for pull requests, please open an issue first.
