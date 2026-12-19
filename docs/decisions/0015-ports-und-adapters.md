# 0015 – Ports & Adapters: Kern-Crate und App

**Datum:** 2026-12-19 · **Status:** angenommen (Schritt 12)

## Kontext
Die Logik war schon weitgehend frei von Rune, cpal und midir (Leitidee 3 in [[architecture]]), aber nur per Disziplin. `main.rs` (4 600 Zeilen) und `playback.rs` (2 700) waren schwer zu lesen, mehrere Module mischten einen reinen Teil mit einem Adapter (`audio`, `input`, `midi_out`, `library`, `soundfonts`), und `Timeline` hing an `rune::Color`. Analyse und Plan: [[architecture-refactoring]].

## Entscheidung
- **Zwei Crates in einem Workspace.** `crates/mypiano-core`: Domäne, Wiedergabe, Engine, Übungslogik, Bibliotheksmodell und die Ports. Die App bleibt das Wurzelpaket (`my-piano`, bin `mypiano`), damit `rune bundle`, `scripts/install.sh`, `cargo run -- --snap` und die Asset-Pfade unverändert bleiben. `default-members` enthält beide, also testet `cargo test` beide.
- **Grenzregel:** Das Core-Crate hängt nur an `std`, `midly`, `rtrb` und `triple_buffer`. Kein `rune*`, `cpal`, `midir`, `rustysynth`. Prüfbar mit `cargo tree -p mypiano-core`: Die Crates stehen gar nicht in seiner `Cargo.toml`, ein Verstoß kompiliert also nicht.
- **Ports** an einer Stelle (`mypiano_core::ports`): `Clock`, `Synth`, `MidiPort`, `TimeSource` (Stream-Uhr), `Wake` (= Typ von `rune::Waker`), `LibraryStore` (mit `Loaded`) und `KeyboardWatcher`. Adapter in `src/adapters/`: `cpal_output`, `soundfont_synth` (`RustySynth`), `midir_in` (`MidirWatcher`), `midir_out` (`MidirPort`), `library_file` (`Store`), `soundfont_dir`.
- **`State` bleibt in der App** und hält `Option<Box<dyn LibraryStore>>` und `Box<dyn KeyboardWatcher>`. Den echten Speicherort der Bibliothek bestimmt nur `main()` (Test `library_location_is_only_decided_in_main`).
- **Pfade bleiben:** `src/main.rs` re-exportiert die Kern-Module (`pub use mypiano_core::{song, playback, …}`), `crate::song::Song` gilt in der App weiter.
- **Test-Helfer** des Kerns (`Song::load`, `Voice::for_test`, `FakeKeyboard::up`, Helfer-Module von `library` und `timeline`) stehen hinter dem Feature `test-support`. Die App schaltet es nur in `[dev-dependencies]` ein. `cfg(test)` gilt ja nur im jeweils getesteten Crate.
- Clippy prüft im Kern auch die Lints für öffentliche Bibliotheks-API, die in der Binary nicht griffen. Dafür bekamen `WallClock` und `VirtualClock` ein `Default` (wie `new()`) und `KeyRange` ein `is_empty()` (immer `false`). Lints werden nicht abgeschaltet.

## Alternativen
- **App nach `crates/mypiano-app`:** symmetrischer, aber mehr Risiko für `rune bundle` und Pfade, ohne Nutzen. Später ein eigener kleiner Schritt.
- **Ring-Traits statt `rtrb`/`triple_buffer` im Kern:** Beide sind reine, plattformfreie Datenstrukturen, und die Engine *ist* lock-freier Austausch. Eigene Traits wären Umbau ohne Gewinn.
- **Ports für Anzeige (`FrameSink`), Dateisystem, Menü:** je nur eine Implementierung, also kein Trait (siehe [[architecture-refactoring]] 4.4).
- **`State` als `Session` ins Core:** sinnvoll, aber ein eigener Schritt (4.5 im Plan), erst nach „Hände trennen“.

## Folgen
- Neue Domänenlogik (z. B. Schritt 13, Hände trennen) gehört ins Core und wird dort ohne Rune-Runtime getestet.
- Typen im Kern, die die App braucht, müssen `pub` sein, `pub(crate)` reicht nicht mehr.
- Eine neue Klangquelle oder ein neues Eingabegerät ist ein Adapter in der App; Engine und Kern bleiben unberührt.
