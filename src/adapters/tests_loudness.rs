//! Lautstärke mit echten SoundFonts und Songs ([[loudness]]). Alle ignoriert: Sie brauchen den
//! SoundFont-Ordner und die privaten MIDI-Dateien in `assets/midi/`, und sie laufen nur in
//! `--release` in vertretbarer Zeit:
//!
//! `MYPIANO_SOUNDFONT_DIR=~/Library/Application\ Support/myPiano/soundfonts
//! cargo test --release -- --ignored --nocapture loudness_`

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::engine::{Master, SOFT_CLIP_THRESHOLD};
use crate::song::Song;

use super::offline::{self, BLOCK_FRAMES};
use super::soundfont_synth::{LoadedFont, load_soundfont};

const SR: u32 = 48_000;

/// Die fünf gemessenen Songs (privat, nicht im Repo).
pub(super) const SONGS: [&str; 5] = [
    "You Can Win If You Want.mid",
    "Geronimo's Cadillac.mid",
    "With a Little Love.mid",
    "Geronimo.mid",
    "bohemian rhapsody piano solo.mid",
];

pub(super) const TOH: &str = "Timbres Of Heaven";

pub(super) fn font(prefix: &str) -> LoadedFont {
    let dir = std::env::var("MYPIANO_SOUNDFONT_DIR").expect("MYPIANO_SOUNDFONT_DIR setzen");
    let path = std::fs::read_dir(&dir)
        .expect("SoundFont-Ordner")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .find(|p| {
            p.extension().is_some_and(|e| e == "sf2")
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with(prefix))
        })
        .unwrap_or_else(|| panic!("keine SoundFont „{prefix}…“ in {dir}"));
    load_soundfont(&path).unwrap()
}

pub(super) fn song(name: &str) -> Song {
    let path: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("assets/midi")
        .join(name);
    Song::load(&path).unwrap_or_else(|e| panic!("{}: {e:?}", path.display()))
}

/// Größter Betrag und Anteil der Samples über der Clip-Schwelle.
fn peaks(song: &Song, font: &LoadedFont, master: Master) -> (f32, f64) {
    let (mut peak, mut over, mut all) = (0.0f32, 0usize, 0usize);
    offline::render(song, font, SR, master, |data| {
        for x in data {
            peak = peak.max(x.abs());
            over += usize::from(x.abs() > SOFT_CLIP_THRESHOLD);
        }
        all += data.len();
    })
    .unwrap();
    (peak, over as f64 / all as f64)
}

/// Timbres of Heaven übersteuert im Bandmix (Spitzen bis +18 dBFS, [[loudness]]); mit dem
/// Clipper am Ausgang kommt kein Sample über 1,0.
#[test]
#[ignore = "braucht SoundFonts (MYPIANO_SOUNDFONT_DIR) und private MIDI-Dateien, --release"]
fn loudness_toh_band_mix_never_exceeds_one() {
    let toh = font(TOH);
    for name in SONGS {
        let song = song(name);
        let (raw, _) = peaks(&song, &toh, Master::off());
        let (limited, share) = peaks(&song, &toh, Master::built_in(1.0));
        println!(
            "{name}: ohne {:+.1} dBFS, mit {:+.2} dBFS, {:.3} % über −2 dBFS",
            20.0 * raw.log10(),
            20.0 * limited.log10(),
            100.0 * share
        );
        assert!(limited <= 1.0, "{name}: {limited}");
    }
}

/// Kosten des Clippers im Callback: einmal isoliert auf echten (übersteuerten) Puffern, einmal
/// als Unterschied der ganzen Engine mit und ohne.
#[test]
#[ignore = "braucht SoundFonts (MYPIANO_SOUNDFONT_DIR) und private MIDI-Dateien, --release"]
fn loudness_clipper_cost() {
    let toh = font(TOH);
    let song = song(SONGS[1]);
    // Echte Puffer sammeln, getrennt in links/rechts.
    let mut blocks: Vec<(Vec<f32>, Vec<f32>)> = Vec::new();
    offline::render(&song, &toh, SR, Master::off(), |data| {
        let left = data.iter().step_by(2).copied().collect();
        let right = data.iter().skip(1).step_by(2).copied().collect();
        blocks.push((left, right));
    })
    .unwrap();
    let mut master = Master::built_in(1.0);
    let mut work: Vec<(Vec<f32>, Vec<f32>)> = blocks.clone();
    let mut spent = Duration::ZERO;
    let rounds = 20;
    for _ in 0..rounds {
        for ((l, r), (wl, wr)) in blocks.iter().zip(&mut work) {
            wl.copy_from_slice(l);
            wr.copy_from_slice(r);
        }
        let t = Instant::now();
        for (wl, wr) in &mut work {
            master.apply(wl, wr);
        }
        spent += t.elapsed();
    }
    let calls = (rounds * blocks.len()) as f64;
    let per_block_us = spent.as_secs_f64() * 1e6 / calls;
    let budget_us = BLOCK_FRAMES as f64 / f64::from(SR) * 1e6;
    println!(
        "Clipper isoliert: {per_block_us:.2} µs je {BLOCK_FRAMES} Frames ({:.3} % des Puffers von {budget_us:.0} µs)",
        100.0 * per_block_us / budget_us
    );

    // Ganze Engine, abwechselnd ohne und mit, je drei Läufe, bester zählt.
    let run = |master: fn() -> Master| {
        (0..3)
            .map(|_| {
                let t = Instant::now();
                offline::render(&song, &toh, SR, master(), |_| {}).unwrap();
                t.elapsed()
            })
            .min()
            .unwrap()
    };
    let (off, on) = (run(Master::off), run(|| Master::built_in(1.0)));
    let n = blocks.len() as f64;
    println!(
        "Engine je Puffer: ohne {:.1} µs, mit {:.1} µs",
        off.as_secs_f64() * 1e6 / n,
        on.as_secs_f64() * 1e6 / n
    );
    assert!(per_block_us < 0.05 * budget_us, "{per_block_us} µs");
}

const GENERALUSER: &str = "GeneralUser";
/// Die drei geprüften SoundFonts mit eigenem Ausgleich.
const OTHERS: [&str; 3] = [TOH, "Arachno", "MuseScore_General"];
/// Ziel: Abstand zu GeneralUser je Song nach dem Ausgleich (entschieden 29.12.2026).
const TOLERANCE_DB: f64 = 3.0;

/// `REFERENCE_LUFS` ist die Lautheit des Referenzstücks mit GeneralUser GS auf dem Weg der App.
#[test]
#[ignore = "braucht SoundFonts (MYPIANO_SOUNDFONT_DIR), --release"]
fn loudness_reference_matches_generaluser() {
    let lufs = super::font_level::measure(&font(GENERALUSER)).unwrap();
    println!("GeneralUser: {lufs:.3} LUFS");
    assert!(
        (lufs - super::font_level::REFERENCE_LUFS).abs() < 0.05,
        "{lufs} statt {}",
        super::font_level::REFERENCE_LUFS
    );
}

/// Nach dem Ausgleich liegen die fünf Songs mit TOH, Arachno und MuseScore je innerhalb
/// ±3 dB von GeneralUser.
#[test]
#[ignore = "braucht SoundFonts (MYPIANO_SOUNDFONT_DIR) und private MIDI-Dateien, --release"]
fn loudness_compensation_brings_songs_close_to_generaluser() {
    use super::font_level::{REFERENCE_LUFS, measure, measure_song};
    let songs: Vec<Song> = SONGS.iter().map(|n| song(n)).collect();
    let gu = font(GENERALUSER);
    let reference: Vec<f64> = songs
        .iter()
        .map(|s| measure_song(s, &gu).unwrap())
        .collect();
    drop(gu);
    let mut worst: f64 = 0.0;
    for name in OTHERS {
        let f = font(name);
        let gain_db = REFERENCE_LUFS - measure(&f).unwrap();
        let mut line = format!("{name}: Ausgleich {gain_db:+.2} dB, Abstand je Song");
        let mut errors = Vec::new();
        for (s, gu_lufs) in songs.iter().zip(&reference) {
            let error = measure_song(s, &f).unwrap() + gain_db - gu_lufs;
            line += &format!(" {error:+.2}");
            errors.push(error);
        }
        println!("{line}");
        for (n, e) in SONGS.iter().zip(&errors) {
            assert!(e.abs() <= TOLERANCE_DB, "{name}, {n}: {e:+.2} dB");
            worst = worst.max(e.abs());
        }
    }
    println!("größter Abstand: {worst:.2} dB");
}
