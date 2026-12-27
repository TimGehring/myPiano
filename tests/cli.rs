//! Die echte Binary mit unbekanntem Schalter: Meldung, Exit-Code 2, kein Fenster. Sicherheitsnetz:
//! Läuft sie nach 10 s noch (Fenster offen), wird sie beendet und der Test schlägt fehl. Die
//! Bibliothek zeigt auf ein leeres Temp-Verzeichnis, nie auf die echte. Die Sprache ist fest
//! (`MYPIANO_LANG`, gilt im Debug-Build), sonst hinge der Text von der Systemsprache ab.

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn run(args: &[&str]) -> (Option<i32>, String, String) {
    run_in("de", args)
}

fn run_in(lang: &str, args: &[&str]) -> (Option<i32>, String, String) {
    let dir = std::env::temp_dir().join(format!("mypiano-cli-test-{}", std::process::id()));
    let mut child = Command::new(env!("CARGO_BIN_EXE_mypiano"))
        .args(args)
        .env("MYPIANO_LIBRARY_DIR", &dir)
        .env("MYPIANO_LANG", lang)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("startet");
    let start = Instant::now();
    loop {
        if child.try_wait().unwrap().is_some() {
            break;
        }
        if start.elapsed() > Duration::from_secs(10) {
            child.kill().ok();
            child.wait().ok();
            panic!("{args:?}: läuft nach 10 s noch (Fenster offen?)");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let out = child.wait_with_output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn an_unknown_switch_exits_with_2_and_lists_the_valid_ones() {
    let (code, _, err) = run(&["--bogus"]);
    assert_eq!(code, Some(2), "{err}");
    assert!(err.contains("Unbekannter Schalter: --bogus"), "{err}");
    for name in [
        "--song",
        "--soundfont",
        "--sync-test",
        "--chords",
        "--help",
        "--version",
    ] {
        assert!(err.contains(name), "{name} fehlt:\n{err}");
    }
}

#[test]
fn help_and_version_print_and_exit_0() {
    let (code, out, _) = run(&["--version"]);
    assert_eq!(code, Some(0));
    assert!(out.starts_with("myPiano "), "{out}");
    let (code, out, _) = run(&["--help"]);
    assert_eq!(code, Some(0));
    assert!(out.contains("--song"), "{out}");
}

#[test]
fn messages_follow_the_language() {
    let (code, _, err) = run_in("en", &["--bogus"]);
    assert_eq!(code, Some(2), "{err}");
    assert!(err.contains("Unknown flag: --bogus"), "{err}");
    let (_, out, _) = run_in("en", &["--help"]);
    assert!(out.contains("Usage: mypiano [OPTIONS]"), "{out}");
}
