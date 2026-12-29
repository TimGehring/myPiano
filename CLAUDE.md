# myPiano

Desktop-App (zuerst macOS), die Songs als Falling-Notes-Klavierübungen darstellt: fallende Noten über einer Klaviatur, Spur wählbar (Melodie/Begleitung), langsamer abspielbar, mit Noten- und Akkordnamen.

## Stack
- Rust (Toolchain gepinnt in `rust-toolchain.toml`, gleich wie Rune)
- UI: [Rune](https://github.com/anomalyco/rune), pre-release, gepinnt auf eine `dev`-rev in `Cargo.toml`; Controls (Slider) aus `rune-kit`, gleiche rev
- `midly` (MIDI), `rustysynth` + `cpal` (Audio, SoundFont siehe `docs/decisions/0005-soundfont.md`), `rtrb` + `triple_buffer` (Audio-Thread)
- `midir` (MIDI-Keyboard, siehe `docs/decisions/0012-midi-keyboard-und-warte-modus.md`)

## Arbeitsweise
- Den Nutzer mit „du“ ansprechen (nicht „Sie“).
- Architektur, Planung und Backlog entstehen im Chat und landen in `docs/`. Implementiert wird hier mit Claude Code.
- **Vor jeder Aufgabe lesen:** `docs/architecture.md`, `docs/roadmap.md`, `docs/rune-notes.md`.
- Für Rune-Arbeit den Projekt-Skill `.claude/skills/rune/SKILL.md` nutzen (aus der gepinnten rev übernommen).
- Bei Rune-Problemen zuerst Rune-Issues, CHANGELOG und Beispiele durchsuchen, bevor ein eigener Workaround gebaut wird.
- Rune hat kaum Doku. Bei API-Fragen in dieser Reihenfolge nachsehen: Rune-Quellcode der gepinnten rev (`~/.cargo/git/checkouts/rune-*`), `crates/rune/README.md`, `examples/` (Start: `examples/hello`). **Alles Neue, was du über Rune lernst, in `docs/rune-notes.md` eintragen.**
- Architekturentscheidungen als kurze ADR in `docs/decisions/` festhalten.
- Git: privates Solo-Projekt, Commits direkt auf `main`, kein Branch nötig. Committen und pushen nur nach Rückfrage.
- **Nur eine Claude-Code-Sitzung pro Repo gleichzeitig.** Ist parallele Arbeit nötig, jede Sitzung in einem eigenen `git worktree` (eigener Ordner, eigenes `target/`). Perf-Messungen (`scripts/perf.sh`, Offline-Messungen mit Zeitangaben) nie, während eine andere Sitzung baut oder rendert: Sie verfälschen CPU- und Zeitwerte. Uncommittete Änderungen, die nicht aus der eigenen Sitzung stammen, nicht anfassen und nicht mitcommitten (`git add` nur mit ausdrücklichen Pfaden).
- **CI:** Vor dem Push lokal auf macOS prüfen (`cargo fmt --check`, `cargo clippy --workspace --all-targets`, `cargo test`). Ein Push, der Code ändert, startet nur den Windows-Job: diesen abwarten (`gh run list`, `gh run watch`) und ein rotes Ergebnis sofort melden. macOS läuft nachts auf `main` (schedule) oder von Hand (`gh workflow run ci.yml`); rote Nacht-Läufe beim nächsten Bericht melden (`gh run list --workflow ci.yml --event schedule -L 3`). Reine Doku-Commits lösen keinen Lauf aus. Windows-Paket-Job nur von Hand (`docs/windows-port.md`, *CI-Läufe*).

## Rune-Bump (alle 1–2 Wochen)
Rune auf die aktuelle `dev`-rev heben (`git ls-remote https://github.com/anomalyco/rune dev`), immer mit diesem Ablauf und Rückfrage vor dem Commit:
1. **Vorher sichern** (noch alte rev): `scripts/snapshots.sh target/rune-before`; Release-Binary `cargo build --release --features rune/tooling` nach `target/perf-bin/mypiano-<alt>` kopieren.
2. **Bumpen:** alle fünf revs in `Cargo.toml` (`rune`, `rune-kit`, `rune-sha`, `rune-json`, `rune-objc`) und die sechste in `tools/start-probe/Cargo.toml` (dort auch `rust-toolchain.toml`), Toolchain mit Runes `rust-toolchain.toml` vergleichen, `rune-cli` für die neue rev installieren (siehe `docs/rune-notes.md` „App-Bundle“). Rune-Skill aus der neuen rev übernehmen: `skills/rune/SKILL.md` des Checkouts nach `.claude/skills/rune/SKILL.md`, Kopfkommentar und Link-Hinweis behalten, rev darin anpassen.
3. **Prüfen:** `cargo test`, `cargo clippy --workspace --all-targets`; `scripts/snapshots.sh target/rune-after` und `scripts/snapshots.sh --compare target/rune-before target/rune-after` – jede Abweichung ansehen und in `docs/rune-notes.md` begründen; `tools/blank-window/` je 20 Starts minimal + echte App (README dort); Prüflauf im Fenster `scripts/pruef_fenster.py`.
4. **Messen:** `scripts/perf.sh` mit alter und neuer Binary direkt nacheinander (Bildschirm entsperrt, `MYPIANO_PERF_BIN`, siehe Kopf von `scripts/perf.sh`), Vorher/Nachher-Tabelle mit `scripts/perf.sh --table A B` in `docs/performance.md`, verletzte Budgets markieren.
5. **Notieren:** Zeile in der Pin-Tabelle von `docs/rune-notes.md` (rev, Toolchain, API-Anpassungen, Befunde). Im Bericht die Änderungen am Rune-Skill nennen (`git diff .claude/skills/rune/SKILL.md`), besonders neue oder geänderte „Key invariants“.
6. **Aufräumen** (sonst wächst `target/` mit jeder rev, Ende 2026 auf 77 GB, fast nur Artefakte alter revs): `target/debug`, `target/ios-build`, die Cross-Target-Ordner (`target/aarch64-apple-ios-sim`, `target/x86_64-pc-windows-msvc`) und Neben-Builds dieses Bumps (Worktrees, `start-probe-target`, Prüf-/Perf-Bibliotheksordner) löschen, danach `cargo build` und `cargo test`, damit `debug` mit der neuen rev wieder steht. In `target/perf-bin/` nur die Binary der vorigen und der neuen rev behalten. Snapshot-Ordner (`target/rune-before`, `-after` usw., je ~5–10 MB) dürfen bleiben. `target/ios` enthält in `device/old-profiles/` beiseitegelegte iPad-Profile von `scripts/ios-device.sh`: nicht ungefragt löschen. Größe vorher/nachher im Bericht nennen (`du -sh target`).

## Konventionen
- Funktions-, Variablen- und Typnamen immer auf Englisch. Kommentare und Docs dürfen Deutsch sein.
- **UI-Texte nur über die Texttabelle** `src/i18n/` (`DE` und `EN` nebeneinander, [[0026-zwei-sprachen-texttabelle]]), nie als Literal in `src/ui/` oder im Kern. Englisch kurz und natürlich, keine wörtliche Übersetzung. Notennamen nur über `theory` (`NoteNaming`: deutsch H/B, englisch B/Bb; ohne Wahl wie die UI-Sprache).
- Kein `unsafe` (`#![forbid(unsafe_code)]`).
- `cargo fmt` und `cargo clippy` vor jedem Commit.
- Lints/Checks nie abschalten ohne Rückfrage; kleine Fixes ok.
- **Kern-Regel:** `crates/mypiano-core` hängt nur an `std`, `midly`, `rtrb`, `triple_buffer`; nie Rune, cpal, midir, rustysynth oder Dateizugriff. Neue Domänenlogik gehört dorthin, Geräte, Dateien und UI in die App (`src/adapters/`, `src/app/`, `src/ui/`), angebunden über `mypiano_core::ports` ([[0015-ports-und-adapters]]).

## Arbeit prüfen
- `cargo test`: Logik (Kern-Crate) und headless UI-Tests (App), beide über `default-members`; `cargo clippy --workspace --all-targets`. Siehe Test in Rune `examples/hello`
- **Tests mit privaten MIDI-Dateien** (urheberrechtlich geschützt, nicht im Repo, z. B. Bohemian Rhapsody in `assets/midi/`) laufen nur mit `MYPIANO_PRIVATE_MIDI=1` (lokal gesetzt; `build.rs` setzt dann `cfg(private_midi)`), sonst meldet `cargo test` sie als „ignored“. Neue solche Tests mit `#[cfg_attr(not(private_midi), ignore = "private MIDI-Datei, nur mit MYPIANO_PRIVATE_MIDI=1")]` markieren. Vor einem Commit mit Teständerungen beides prüfen: `cargo test` und `MYPIANO_PRIVATE_MIDI=1 cargo test`.
- `cargo run -- --snap target/roll.png --scene later`: rendert headless ein PNG (Snapshots immer nach `target/`, das ist schon ignoriert). Damit visuelle Änderungen selbst prüfen.
- **Echte Maus-/Tastatur-Ereignisse** (System Events, CGEvent) nur senden, wenn das myPiano-Fenster nachweislich vorn ist, und das **vor jedem einzelnen Ereignis** prüfen (z. B. `name of first process whose frontmost is true` = `mypiano`), sonst abbrechen. Sonst landen Klicks und Tasten in einer anderen App (ist passiert: ein vom Editor geöffneter Screenshot holte VS Code nach vorn). Wo möglich statt echter Eingaben den Inspect-Socket nutzen (`cargo run` mit `RUNE_INSPECT_SOCKET`, siehe `docs/rune-notes.md` „Echtes Fenster prüfen“; im Bundle gibt es ihn nicht).
- **Nie gegen die echte `library.json`** (`~/Library/Application Support/myPiano/`) testen oder prüfen. Tests nutzen ein eigenes temp-Verzeichnis (`test_support::TempDir`). Den echten Speicherort bestimmt nur `main()` (`Store::default_location()`, Test `library_location_is_only_decided_in_main`); nirgends sonst aufrufen. Prüfläufe im Fenster oder Bundle mit eigenem Ordner starten: `MYPIANO_LIBRARY_DIR=target/pruef-library cargo run` bzw. `open --env MYPIANO_LIBRARY_DIR=/abs/pfad target/bundle/myPiano.app`.
