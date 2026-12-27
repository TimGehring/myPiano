# Start-Probe: leeres Rune-Fenster mit Startmarken

Misst, wie schnell ein Rune-Fenster **ohne unseren Code** sein erstes Bild zeigt (gleiche rev wie `Cargo.toml`, beim Bump mitziehen). Gibt nach dem ersten Bild Runes Startmarken (`rune::marks`) als eine JSON-Zeile aus, in ms seit Prozessstart, und beendet sich. Damit lässt sich ein langsamer Start Rune oder der App zuordnen (Befund 2026-12-27: [[performance]], *Langsame Starts: Ursache gefunden*).

```sh
cd tools/start-probe
CARGO_TARGET_DIR=../../target/start-probe-target cargo build --release
for i in $(seq 1 20); do ../../target/start-probe-target/release/start-probe; sleep 1.5; done > ../../target/start-probe.jsonl
```

Wichtige Felder: `window.native` (Fenster da), `frame.first.presented`, `frame.first.on_display` (wirklich angezeigt). In myPiano stehen dieselben Marken im Perf-Log als `launch_marks` (`MYPIANO_PERF`), dazu die Schritte von `setup` als Ereignis `setup`.
