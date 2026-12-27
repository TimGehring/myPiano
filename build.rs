//! Tests mit privaten MIDI-Dateien (urheberrechtlich geschützt, nicht im Repo, siehe
//! `.gitignore`) laufen nur mit `MYPIANO_PRIVATE_MIDI=1`: Dann ist `cfg(private_midi)` gesetzt.
//! Ohne die Variable meldet `cargo test` sie als „ignored“ (`#[cfg_attr(not(private_midi),
//! ignore = …)]`). Fehlt eine Datei trotz Variable, scheitert der Test.

fn main() {
    println!("cargo::rustc-check-cfg=cfg(private_midi)");
    println!("cargo::rerun-if-env-changed=MYPIANO_PRIVATE_MIDI");
    if std::env::var_os("MYPIANO_PRIVATE_MIDI").is_some_and(|v| v == "1") {
        println!("cargo::rustc-cfg=private_midi");
    }
}
