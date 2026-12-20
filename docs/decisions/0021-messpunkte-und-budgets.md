# 0021 – Messpunkte in der App, nur per Umgebungsvariable; Budgets

**Datum:** 2026-12-19 · **Status:** angenommen (Schritt 17, Teil 1)

## Kontext
Für das Performance-Audit (Schritt 17) und jeden künftigen Rune-Bump braucht es wiederholbare Zahlen aus dem echten Fenster: Dauer des Audio-Callbacks gegen den Puffer, Frame-Zeiten, Display-Clock, Zeiten beim Start und beim Song-Öffnen, CPU und Speicher. Headless (`--snap`) misst nur den Render-Pfad ohne Audio, die Test-Runtime gar kein echtes Fenster ([[performance]]).

## Entscheidung
- **Messpunkte bleiben im Code** (`src/perf.rs`), aktiv nur mit `MYPIANO_PERF=DATEI`. Ohne die Variable kostet jeder Punkt eine `OnceLock`-Abfrage; `on_frame_encoded` wird gar nicht registriert, im Callback wird nicht einmal die Zeit gelesen. Gleiche Binary für Messung und Alltag, kein Cargo-Feature (das bräuchte eigene Builds und würde vergessen).
- **Im Audio-Callback nur zählen:** zwei `Instant::now`, atomare Additionen in ein vorab angelegtes Histogramm (5-µs-Fächer). Keine Allokation, kein Lock, keine Ausgabe; ausgewertet wird beim Ende des Streams außerhalb des Callbacks oder beim Beenden. So misst die Messung nicht sich selbst.
- **Im Kern** nur, was ohne Messcode nicht ginge: `Song::from_bytes_timed` (Import in Schritten, gleiches Ergebnis wie `from_bytes`) und `Engine::is_playing`. Keine Abhängigkeit vom Messmodul.
- **CPU und Speicher von außen** (`ps`, `vmmap`), weil `getrusage`/`task_info` `unsafe` bräuchten (`#![forbid(unsafe_code)]`). Die Display-Clock misst ihre Arbeitszeit selbst (Wandzeit ohne Schlaf ≈ CPU, sie blockiert nicht).
- **Steuerung nur über den Inspect-Socket**, wie beim Prüflauf ([[rune-notes]]). Bildschirm muss entsperrt sein.
- **Budgets** als Vorschlag in [[performance]]; das Skript markiert Verletzungen (✅/❌).

## Alternativen
- **Cargo-Feature `perf`:** null Kosten ohne Feature, aber eigene Builds für jede Messung und ein Bundle, das sich nie messen lässt. Verworfen, die Kosten ohne Variable sind vernachlässigbar.
- **Externer Profiler (Instruments, `sample`):** gut zum Suchen, aber nicht wiederholbar als Tabelle und ohne Wissen über Puffer-Budget und Song-Phasen. Bleibt Werkzeug für Teil 2.
- **Messung in der Test-Runtime:** kein echtes Fenster, kein Audio. Nur für Logik-Zeiten tauglich.

## Nachtrag (2026-12-20, Schritt 17 Teil 2)
- **Budget „CPU beim Abspielen“ von < 25 % auf < 30 % gehoben.** Ein fester Preis pro Bild liegt in Rune und macOS: Mit fast leerer Roll kostet die Wiedergabe bei 60 Hz schon ~21 % eines Kerns (~1,1 ms `update` plus Präsentieren/Rendern pro Bild), dazu ~3 % Audio. Erreicht nach Teil 2: 25–27 %. Weiter nach unten nur mit Rune ([[rune-issue-live-offset-nodes]]) oder niedrigerer Bildrate.
- **Neues Budget „Frame mit View-Neubau“ < 16,7 ms** (ein Bild bei 60 Hz): Seit die Roll nur ihren Ausschnitt mountet ([[0003-zeitachse-live-bindings]]), baut die View alle paar Sekunden neu. Diese Frames misst das Skript getrennt; dafür zählt `perf::view_built` die `view`-Aufrufe bis zum nächsten gezeichneten Frame (`vb` im Frame-Ereignis). Die übrigen Frame-Budgets (p95 < 4 ms, p99 < 8,3 ms) gelten unverändert für alle Frames.
- Ergebnisse und Begründung: [[performance]].

## Nachtrag (2026-12-20, Schritt 17 Teil 3)
- Den Neubau an Abschnittsgrenzen gibt es nicht mehr (`roll_window` in `poll` ist durch `El::virtual_items` ersetzt, [[0003-zeitachse-live-bindings]]). Das Budget **„Frame mit View-Neubau“ heißt jetzt „Frame mit Ausschnittswechsel“** (< 16,7 ms) und gilt für die Frames, in denen Rune die Items der Roll tauscht. Dafür zählt `perf::roll_switched` die Wechsel bis zum nächsten gezeichneten Frame (`rw` im Frame-Ereignis); `vb` bleibt und muss beim Abspielen 0 sein.

