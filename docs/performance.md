# Performance

Schritt 17, Teil 1: messen, nichts optimieren; Teil 2: optimieren, was die Messung zeigte. Messpunkte, Ablauf, Budgets und Ergebnisse. Der Rune-Bump-Ablauf, der diese Messung einschließt, steht in `CLAUDE.md` („Rune-Bump“).

## Messen

```sh
scripts/perf.sh LABEL                       # baut Release + rune/tooling, 3 Hauptläufe, ~13 min, hörbar
scripts/perf.sh --table VORHER NACHHER      # Vorher/Nachher-Tabelle aus target/perf/*/results.json
MYPIANO_PERF_BIN=target/perf-bin/mypiano-4434ae9 MYPIANO_PERF_RUNE=4434ae9 scripts/perf.sh vorher
```

- **Immer Release** mit `rune/tooling` (nur für den Inspect-Socket; ändert laut [[rune-notes]] nur Start und Devtools, nicht den Render-Pfad), **eigener Bibliotheksordner** pro Lauf (`target/perf/LABEL/lib-*`), SoundFonts aus Application Support nur gelesen (Symlinks). Nie die echte `library.json`.
- Gesteuert nur über den Inspect-Socket (keine echten Maus-/Tastatur-Ereignisse). **Der Bildschirm muss entsperrt sein**, sonst zeichnet das Fenster nicht; das Skript bricht dann ab und hält das Display während der Messung mit `caffeinate` wach.
- Pro Lauf (Standard 3 Hauptläufe, 5 Starts, 5× öffnen, 60 s Wiedergabe, 30 s Ruhe, vorab ein verworfener Aufwärmstart):
  - **A** Startbildschirm ohne SoundFont: Start bis erstes Bild, Speicher nach Start.
  - **B** Bohemian Rhapsody mit GeneralUser GS: Start bis erstes Bild und bis Ton, Speicher, Ruhe (pausiert, Fenster offen, Ton an), Preset „Alles“ (alle Stimmen hörbar) 60 s abspielen, Song 5× öffnen (abwechselnd `test.mid` / Bohemian, gemessen wird Bohemian), Wechsel auf Salamander (Speicherspitze, Ladezeit), 60 s mit Salamander.
  - **Headless** wie bisher: `--snap --scene playing --at 30 --size 1440x900` mit Bohemian, 3×.
- Werte: Mittel / p50 / p95 über die Läufe; bei Frames und Song öffnen über alle Einzelwerte.

### Messpunkte in der App (`src/perf.rs`)
Nur mit `MYPIANO_PERF=DATEI` aktiv, sonst kostet jeder Messpunkt eine Abfrage eines `OnceLock`. Die App schreibt eine JSON-Zeile pro Ereignis.

| Was | Wie |
|---|---|
| Audio-Callback | Um `Engine::process` zwei `Instant::now`, Dauer in ein vorab angelegtes Histogramm (5-µs-Fächer bis 20 ms, `AtomicU32`), getrennt nach Wiedergabe und Stand; Überlauf = Dauer > Puffer (Frames / Sample-Rate), verspätet = Abstand zum vorigen Callback > 1,5 Puffer. **Allokationsfrei**, ausgewertet beim Ende des Streams (im UI- bzw. Ausklang-Thread) oder beim Beenden. Dazu cpal-Fehlermeldungen („A buffer underrun or overrun occurred“) |
| Frames im Fenster | `App::on_frame_encoded`: pro gezeichnetem Bild `update_ms` + `encode_ms` (CPU-Wandzeit im UI-Thread, nicht GPU) |
| Display-Clock | Arbeitszeit pro Tick (ohne Schlaf), kumuliert; ein Sampler-Thread schreibt sie 1× pro Sekunde |
| Song öffnen | Schritte in `open_song`/`replace_song`: Datei lesen, MIDI parsen (`Song::from_bytes_timed`), Song bauen, Hände trennen, Hash, Akkorde, View-Daten, alte Uhr ablösen, Bibliothek, „Zuletzt geöffnet“; danach „nächstes Bild“ (erster Frame danach) und „spielbereit“ (neue Uhr installiert) |
| SoundFont laden | `load_audio`: lesen (`load_soundfont`) und Synth + Stream starten |
| CPU, Speicher | von außen: `ps -o time` (CPU-Zeit des Prozesses), `vmmap --summary` (Physical footprint, aktuell und Spitze), `ps -o rss` alle 50 ms während des Wechsels |

## Budgets

| Bereich | Budget | Warum |
|---|---|---|
| Audio-Callback p99 | < 50 % des Puffers (512 Frames = 11,6 ms → < 5,8 ms) | Luft für Systemlast und kleinere Puffer (Bluetooth, 256 Frames) |
| Audio-Callback max | < 100 %, 0 Überläufe, 0 cpal-Meldungen beim Abspielen | Ein Überlauf ist ein hörbarer Knackser |
| Frame im Fenster p95 / p99 | < 4 ms / < 8,3 ms | 120 Hz (ProMotion) = 8,3 ms pro Bild, halbes Bild Reserve |
| Frame mit Ausschnittswechsel der Roll, max | < 16,7 ms | seit Teil 2: einzelne Frames alle paar Sekunden (bis Teil 2 mit View-Neubau, seit Teil 3 nur Remount über `virtual_items`); die Wiedergabe läuft mit 60 Hz, also kein ausgelassenes Bild |
| Frame headless p95 | < 4 ms | wie bisher (Schritt 2 und 7) |
| CPU in Ruhe (pausiert, Fenster offen) | < 1 % | „Zero work at rest“; die App läuft beim Üben lange offen |
| CPU beim Abspielen (ganzer Prozess) | < 30 % eines Kerns (bis Teil 2: 25 %) | Akku, Lüfter; Übe-Sitzungen dauern. **Gehoben in Teil 2:** Ein fester Preis pro Bild liegt in Rune und macOS, nicht bei uns: Schon mit fast leerer Roll (test.mid) kostet die Wiedergabe bei 60 Hz ~21 % eines Kerns (~1,1 ms `update` pro Bild plus Präsentieren und Rendern), dazu ~3 % Audio. 25 % ließe kaum Raum für die Noten selbst; mit Roll-Ausschnitt und 60 Hz liegen wir bei 25–27 %. |
| Display-Clock-Thread | < 1 % | rechnet nur Live-Werte |
| Speicher nach Start / mit GeneralUser | < 100 MB / < 200 MB | |
| Speicher mit Salamander | < Dateigröße + 300 MB | rustysynth hält alle Samples im Speicher |
| Speicherspitze beim SoundFont-Wechsel | < 150 MB über dem Stand danach | Die alte SoundFont lebt bis zum Ausklang (300 ms) mit |
| Start bis erstes Bild | < 500 ms | |
| Start bis Ton bereit | < 1 s | |
| Song öffnen (UI-Thread) / bis spielbereit | < 100 ms / < 200 ms | Klick fühlt sich sofort an |
| SoundFont laden GeneralUser / Salamander | < 300 ms / < 3 s | |

## Ergebnisse

### Headless (wie bisher)
Bohemian Rhapsody, `--scene playing --at 30`, 1440×900, Release + tooling, je 3 Läufe abwechselnd, ms CPU pro Frame:

| | Rune `4434ae9` | Rune `98390fe` | Budget |
|---|---|---|---|
| Mittel | 1,18 | 1,29 (+9 %) | |
| p50 | 1,17 | 1,28 | |
| p95 | 1,23 | 1,35 | < 4 ms ✅ / ✅ |
| p99 | 1,26–1,33 | 1,39–1,47 | |
| über 16,7 ms | 0 von 1800 | 0 von 1800 | |

### Im Fenster: Vorher/Nachher (Rune-Bump `4434ae9` → `98390fe`)
Gemessen am 2026-12-20, direkt hintereinander mit den gesicherten Binaries (`target/perf-bin/`), Bildschirm entsperrt, Netzteil, MacBook-Pro-Lautsprecher (44,1 kHz, 512 Frames), Fenster in Standardgröße (2560×1600 Pixel, Retina). Beide Läufe ohne Abbruch. Erzeugt mit `scripts/perf.sh --table vorher-4434ae9 nachher-98390fe`. Die Headless-Zeile darin stammt aus den 3 Headless-Läufen je Messung, die Tabelle oben aus den abwechselnden Läufen am Vortag.

- **vorher-4434ae9**: Commit `77b9b6e`, Rune `4434ae9`, 2026-12-20 10:10, 3 Hauptläufe, 5 Starts, 5× öffnen pro Lauf, 60 s Wiedergabe, 30 s Ruhe
- **nachher-98390fe**: Commit `77b9b6e`, Rune `98390fe`, 2026-12-20 10:19, 3 Hauptläufe, 5 Starts, 5× öffnen pro Lauf, 60 s Wiedergabe, 30 s Ruhe

Werte: Mittel / p50 / p95 über die Läufe (bei Frames und Song öffnen über alle Einzelwerte). Budget: ✅ eingehalten, ❌ verletzt (geprüft wird der p95-Wert bzw. das Maximum).


**Audio-Callback, GeneralUser GS, Bohemian alle Stimmen**

| Messung | Vorher (vorher-4434ae9) | | Nachher (nachher-98390fe) | | Budget |
|---|---|---|---|---|---|
| Puffer | 512 Frames = 11,61 ms |  | 512 Frames = 11,61 ms |  |  |
| Dauer Mittel (ms) | 0,293 / 0,294 / 0,298 |  | 0,293 / 0,292 / 0,301 |  |  |
| Dauer p50 (ms) | 0,263 / 0,265 / 0,270 |  | 0,265 / 0,265 / 0,270 |  |  |
| Dauer p99 (ms) | 0,623 / 0,620 / 0,640 → 6 % | ✅ | 0,640 / 0,640 / 0,645 → 6 % | ✅ | < 50 % des Puffers |
| Dauer max (ms, schlechtester Lauf) | 0,775 → 7 % | ✅ | 0,812 → 7 % | ✅ | < 100 % (kein Überlauf) |
| Überläufe (Dauer > Puffer) / verspätet (> 1,5 Puffer Abstand) | 0 / 0 von 16 034 | ✅ | 0 / 0 von 16 033 | ✅ | 0 |
| cpal-Meldungen „underrun/overrun“ beim Abspielen | 0 | ✅ | 0 | ✅ | 0 |
| Callback im Stand p50 / p99 (ms, Mittel) | 0,237 / 0,317 |  | 0,187 / 0,342 |  |  |

**Audio-Callback, Salamander, Bohemian alle Stimmen**

| Messung | Vorher (vorher-4434ae9) | | Nachher (nachher-98390fe) | | Budget |
|---|---|---|---|---|---|
| Puffer | 512 Frames = 11,61 ms |  | 512 Frames = 11,61 ms |  |  |
| Dauer Mittel (ms) | 0,389 / 0,389 / 0,394 |  | 0,399 / 0,404 / 0,408 |  |  |
| Dauer p50 (ms) | 0,353 / 0,355 / 0,360 |  | 0,362 / 0,370 / 0,370 |  |  |
| Dauer p99 (ms) | 0,823 / 0,815 / 0,840 → 7 % | ✅ | 0,847 / 0,850 / 0,860 → 7 % | ✅ | < 50 % des Puffers |
| Dauer max (ms, schlechtester Lauf) | 0,985 → 8 % | ✅ | 1,002 → 9 % | ✅ | < 100 % (kein Überlauf) |
| Überläufe (Dauer > Puffer) / verspätet (> 1,5 Puffer Abstand) | 0 / 0 von 16 035 | ✅ | 0 / 0 von 16 035 | ✅ | 0 |
| cpal-Meldungen „underrun/overrun“ beim Abspielen | 0 | ✅ | 0 | ✅ | 0 |
| Callback im Stand p50 / p99 (ms, Mittel) | 0,250 / 0,525 |  | 0,160 / 0,592 |  |  |

**Audio**

| Messung | Vorher (vorher-4434ae9) | | Nachher (nachher-98390fe) | | Budget |
|---|---|---|---|---|---|
| cpal-Meldungen „underrun/overrun“ insgesamt (alle Läufe) | 9 |  | 9 |  |  |

**Frames im Fenster (update + encode, Wiedergabe)**

| Messung | Vorher (vorher-4434ae9) | | Nachher (nachher-98390fe) | | Budget |
|---|---|---|---|---|---|
| GeneralUser: Mittel / p50 / p95 (ms) | 3,66 / 3,75 / 4,25 | ❌ | 3,83 / 3,90 / 4,43 | ❌ | < 4 ms (½ Frame bei 120 Hz) |
| GeneralUser: p99 / max (ms) | 4,48 / 11,07 | ✅ | 4,73 / 6,87 | ✅ | < 8,3 ms (1 Frame bei 120 Hz) |
| Salamander: Mittel / p50 / p95 (ms) | 3,68 / 3,74 / 4,19 | ❌ | 4,01 / 4,11 / 4,64 | ❌ | < 4 ms (½ Frame bei 120 Hz) |
| Salamander: p99 / max (ms) | 4,42 / 7,72 | ✅ | 4,95 / 8,30 | ✅ | < 8,3 ms (1 Frame bei 120 Hz) |
| Bilder pro Sekunde (GeneralUser) | 96 / 100 / 101 |  | 97 / 101 / 101 |  |  |

**Frame-Zeit headless (wie bisher)**

| Messung | Vorher (vorher-4434ae9) | | Nachher (nachher-98390fe) | | Budget |
|---|---|---|---|---|---|
| `--scene playing --at 30`, 1440×900: Mittel / p50 / p95 (ms, Mittel über 3 Läufe) | 1,164 / 1,142 / 1,237 | ✅ | 1,330 / 1,305 / 1,408 | ✅ | < 4 ms |
| p99 (ms) · Instanzen · Layout-Knoten | 1,518 · 1 046 · 23 |  | 1,609 · 1 046 · 23 |  |  |

**CPU**

| Messung | Vorher (vorher-4434ae9) | | Nachher (nachher-98390fe) | | Budget |
|---|---|---|---|---|---|
| Wiedergabe GeneralUser, ganzer Prozess (% eines Kerns) | 42,3 / 43,0 / 43,4 | ❌ | 43,9 / 44,9 / 44,9 | ❌ | < 25 % (¼ Kern) |
| Display-Clock-Thread, Wiedergabe GeneralUser (% eines Kerns · Ticks/s) | 0,100 / 0,102 / 0,106 · 92 | ✅ | 0,093 / 0,095 / 0,095 · 92 | ✅ | < 1 % |
| Wiedergabe Salamander, ganzer Prozess (% eines Kerns) | 44,9 / 44,9 / 45,0 | ❌ | 45,0 / 44,5 / 46,7 | ❌ | < 25 % (¼ Kern) |
| Display-Clock-Thread, Wiedergabe Salamander (% eines Kerns · Ticks/s) | 0,107 / 0,108 / 0,108 · 97 | ✅ | 0,096 / 0,095 / 0,098 · 88 | ✅ | < 1 % |
| Ruhe: pausiert, Fenster offen, Ton an (%) | 1,89 / 1,90 / 1,90 | ❌ | 1,84 / 1,83 / 1,87 | ❌ | < 1 % |
| Ruhe: Display-Clock (%) · gezeichnete Bilder | 0,000 / 0,000 / 0,000 · 0 |  | 0,000 / 0,000 / 0,000 · 0 |  |  |

**Speicher (Physical footprint, MB)**

| Messung | Vorher (vorher-4434ae9) | | Nachher (nachher-98390fe) | | Budget |
|---|---|---|---|---|---|
| nach Start (Startbildschirm, ohne SoundFont) | 63 / 63 / 63 | ✅ | 63 / 63 / 63 | ✅ | < 100 MB |
| Bohemian + GeneralUser (32 MB Datei) | 107 / 107 / 107 | ✅ | 107 / 107 / 107 | ✅ | < 200 MB |
| Bohemian + Salamander (1208 MB Datei) | 1434 / 1434 / 1434 | ✅ | 1434 / 1434 / 1434 | ✅ | < Datei + 300 MB |
| Spitze bis vor dem Wechsel (vmmap peak) | 228 / 228 / 231 |  | 228 / 228 / 230 |  |  |
| Spitze beim Wechsel GeneralUser → Salamander (vmmap peak) · über dem Stand danach | 1434 / 1434 / 1434 · 0 | ✅ | 1434 / 1434 / 1434 · 0 | ✅ | < 150 MB über dem Stand danach |
| RSS-Maximum während des Wechsels (ps, alle 50 ms) | 1066 / 927 / 1353 |  | 1226 / 1361 / 1376 |  |  |

**Zeiten (ms)**

| Messung | Vorher (vorher-4434ae9) | | Nachher (nachher-98390fe) | | Budget |
|---|---|---|---|---|---|
| Start bis erstes Bild, Startbildschirm (in der App ab `main` · ab Prozessstart) | 241 / 130 / 699 · 253 / 146 / 712 | ❌ | 242 / 133 / 714 · 256 / 146 / 726 | ❌ | < 500 ms |
| Start bis erstes Bild, mit `--song` Bohemian (ab `main` · ab Prozessstart) | 332 / 129 / 740 · 342 / 138 / 751 | ❌ | 319 / 129 / 702 · 327 / 135 / 711 | ❌ | < 500 ms |
| Start bis Ton bereit (GeneralUser, ab `main`) | 396 / 183 / 831 | ✅ | 382 / 194 / 763 | ✅ | < 1 s |
| SoundFont laden GeneralUser: lesen · Synth + Stream | 10,1 / 6,8 / 16,8 · 82,1 / 59,5 / 130,1 | ✅ | 9,8 / 7,1 / 16,1 · 66,7 / 56,4 / 88,6 | ✅ | < 300 ms |
| SoundFont laden Salamander: lesen · Synth + Stream | 329 / 314 / 425 · 4,4 / 4,1 / 5,2 | ✅ | 338 / 267 / 482 · 4,6 / 4,4 / 5,2 | ✅ | < 3 s |

**Song öffnen: Bohemian (5925 Noten), ms**

| Messung | Vorher (vorher-4434ae9) | | Nachher (nachher-98390fe) | | Budget |
|---|---|---|---|---|---|
| Datei lesen | 0,352 / 0,207 / 2,399 |  | 0,175 / 0,159 / 0,293 |  |  |
| MIDI parsen (midly) | 0,268 / 0,208 / 0,523 |  | 0,270 / 0,204 / 0,545 |  |  |
| Song bauen (Paarung, Tempo, Stimmen, Raster, Tonart) | 1,747 / 1,743 / 2,602 |  | 1,888 / 1,833 / 3,475 |  |  |
| Hände trennen | 1,823 / 1,819 / 2,444 |  | 1,803 / 1,649 / 2,687 |  |  |
| Hash (SHA-256) | 0,366 / 0,344 / 0,570 |  | 0,033 / 0,032 / 0,045 |  |  |
| Akkorde | 0,559 / 0,581 / 0,652 |  | 0,582 / 0,591 / 0,700 |  |  |
| View-Daten (Timeline, Roll-Noten, Live-Ziele) | 0,402 / 0,400 / 0,657 |  | 0,386 / 0,382 / 0,664 |  |  |
| alte Uhr/Stream ablösen + Laden starten | 45,558 / 45,118 / 52,328 |  | 44,234 / 44,381 / 50,215 |  |  |
| Bibliothek (alter Song, Eintrag) | 0,009 / 0,009 / 0,017 |  | 0,007 / 0,007 / 0,012 |  |  |
| Zuletzt geöffnet + Menü | 0,117 / 0,107 / 0,191 |  | 0,116 / 0,098 / 0,203 |  |  |
| Summe im UI-Thread | 51,249 / 51,609 / 59,189 | ✅ | 49,542 / 48,834 / 57,141 | ✅ | < 100 ms |
| nächstes Bild (update + encode) | 74,628 / 74,700 / 84,558 |  | 72,956 / 72,710 / 80,384 |  |  |
| bis spielbereit (neuer Stream, Ton) | 79,529 / 78,018 / 91,766 | ✅ | 76,450 / 75,661 / 83,798 | ✅ | < 200 ms |

**Frame im Fenster aufgeteilt** (Wiedergabe GeneralUser, je Hauptlauf p50 / p95, ms): `update` 3,58–3,72 / 3,98–4,20 vorher, 3,77–4,05 / 4,17–4,53 nachher; `encode` 0,10–0,12 / 0,20–0,24 in beiden. Die Frame-Zeit ist also fast ganz `update` (Layout, Paint, Instanzen bauen im UI-Thread).

## Einschätzung nach Teil 1 (vor dem Optimieren)
Der Bump selbst ist unauffällig. Audio, Speicher, Laden und Song öffnen sind gleich oder etwas besser. Die Roll braucht pro Frame 4–10 % mehr Zeit im Fenster und ~14 % mehr headless. Kein neuer Budget-Verstoß, aber die beiden knappen Frame-Budgets rücken weiter weg. Alle vier verletzten Budgets waren schon vor dem Bump verletzt.

Wo es sich lohnt, in dieser Reihenfolge:

1. **CPU beim Abspielen ~44 % eines Kerns (Budget 25 %) und Frame-p95 4,2–4,6 ms (Budget 4 ms).** Gleiche Ursache: ~3,8 ms `update` pro Bild bei ~100 Bildern/s ergeben ~38 % eines Kerns. Audio-Callback (~3 %) und Display-Clock (0,1 %) spielen kaum eine Rolle. Im Fenster kostet `update` gut dreimal so viel wie ein ganzer Frame headless (1,2–1,3 ms). Warum, ist nicht untersucht; naheliegend ist die doppelte Pixeldichte (Retina) gegenüber dem Headless-Bild mit 1440×900. Größter Hebel der App, betrifft jede Übe-Minute (Akku, Lüfter). Erst messen, wo `update` die Zeit lässt, dann über Hebel entscheiden, etwa eine an die Roll-Geschwindigkeit gekoppelte Bildrate oder weniger Neuaufbau pro Frame.
2. **Ruhe-CPU 1,8–1,9 % (Budget 1 %).** Die Ursache ist bekannt: Auch pausiert rendert der Stream jeden Puffer durch zwei rustysynth-Synths (Callback im Stand p50 0,16–0,25 ms pro 11,6 ms). Nach dem Ausklang Stille zu schreiben, ohne die Synths zu rendern, wäre klein, gut abgrenzbar und betrifft jede Minute, die die App offen ist. Guter zweiter Schritt.
3. **Start bis erstes Bild, zweigeteilt: ~130 ms oder ~700 ms (p95 ❌).** Das tritt mit beiden Rune-revs gleich auf, auch auf dem Startbildschirm ohne Song und SoundFont, liegt also nicht an unserem Laden. Wahrscheinlich ist es Runes oder macOS' Startpfad (Fenster/Metal). Erst mit Rune klären, eigener Hebel unklar.
4. **Song öffnen: ~45 ms Stream-Abbau im UI-Thread** plus ~73 ms bis zum nächsten Bild. Beides liegt im Budget (UI-Thread ~50 ms, spielbereit ~78 ms). Den Abbau wie beim SoundFont-Wechsel in den Ausklang-Thread zu schieben, spart ~45 ms Hänger pro Öffnen. Billig, aber selten spürbar, deshalb niedrige Priorität.
5. **Kein Handlungsbedarf:** Audio-Callback (p99 6–7 % des Puffers, max ≤ 9 %, 0 Überläufe in ~16 000 Puffern je Lauf und SoundFont), Display-Clock (~0,1 %), Speicher (Salamander ≈ Dateigröße, wie erwartet), SoundFont laden, die Domänenschritte beim Öffnen (zusammen ~5 ms). Die 9 cpal-Meldungen „underrun/overrun“ (3 pro Lauf) fallen alle in Start oder Stream-Wechsel, nie in die Wiedergabe.
6. **Am Rande:** Der Hash (SHA-256 über die MIDI-Datei) ist mit `rune-sha` der neuen rev ~10× schneller (0,37 → 0,03 ms). Ursache nicht untersucht, absolut ohne Bedeutung.

## Teil 2: Optimieren (2026-12-20)
Umgesetzt in dieser Reihenfolge, je gemessen mit `scripts/perf.sh` (gleiche Maschine, Bildschirm entsperrt, Netzteil):

1. **Befund Frame-Kosten** (Profil mit `sample`): Ein Frame geht fast ganz in Runes Paint-Aufbau (`step_motion` → `paint::build` / `keep_*`), nicht in `view` oder Layout. Rune läuft dabei über **alle** Knoten, auch die unsichtbaren: `update` p50 1,25 / 2,16 / 3,60 ms bei 397 / 1416 / 3229 Layout-Knoten (test.mid / Klavier-Solo / Bohemian), ~0,8 µs pro Knoten und Frame. Die Roll in Abschnitte zu gruppieren änderte nichts (4, 8, 16 s: je ~3,6 ms), `RUNE_SPATIAL_NODES=1` auch nicht (nur Scroll-Bereiche). Details: [[rune-notes]]. Issue-Entwurf [[rune-issue-live-offset-nodes]] nicht eingereicht: [#997](https://github.com/anomalyco/rune/issues/997) deckt den Fall ab, Runes Antwort darauf ist `El::virtual_items` (Ausschnitt wechseln ohne `view`-Lauf), bei uns noch nicht genutzt.
2. **60 Hz für die abspielende Roll** (`App::ambient_fps(60.0)`, eine Zeile). Zwischenmessung `t2-fps60`: CPU beim Abspielen 44,9 → 34,0 % (GeneralUser, p50), 44,5 → 36,2 % (Salamander); ein Bild wird teurer (p50 3,90 → 4,74 ms), es gibt aber nur noch 60 statt ~100.
3. **Nur der Ausschnitt um die Position ist gemountet** (`app::roll_window`, [[0003-zeitachse-live-bindings]] Nachtrag): Neubau nur beim Abschnittswechsel (~alle 4–5 s bei 1440×900), dazwischen nie.
4. **Ruhe-CPU:** Stille-Wächter in der Engine; nach 0,5 s Stille ohne Befehl rendert sie die Synths nicht mehr.
5. **Song öffnen:** Der alte Stream wird außerhalb des UI-Threads abgebaut (`drop_clock`).

### Vorher/Nachher (Rune `98390fe`, vor Teil 2 → alles aus Teil 2)
Erzeugt mit `scripts/perf.sh --table nachher-98390fe t2-all`. Budgets schon mit dem neuen Wert für „CPU beim Abspielen“ (< 30 %).

- **nachher-98390fe**: Commit `77b9b6e`, Rune `98390fe`, 2026-12-20 10:19, 3 Hauptläufe, 5 Starts, 5× öffnen pro Lauf, 60 s Wiedergabe, 30 s Ruhe
- **t2-all**: Commit `535b03d`, Rune `98390fe`, 2026-12-20 11:12, 3 Hauptläufe, 5 Starts, 5× öffnen pro Lauf, 60 s Wiedergabe, 30 s Ruhe

Werte: Mittel / p50 / p95 über die Läufe (bei Frames und Song öffnen über alle Einzelwerte). Budget: ✅ eingehalten, ❌ verletzt (geprüft wird der p95-Wert bzw. das Maximum).


**Audio-Callback, GeneralUser GS, Bohemian alle Stimmen**

| Messung | Vorher (nachher-98390fe) | | Nachher (t2-all) | | Budget |
|---|---|---|---|---|---|
| Puffer | 512 Frames = 11,61 ms |  | 512 Frames = 11,61 ms |  |  |
| Dauer Mittel (ms) | 0,293 / 0,292 / 0,301 |  | 0,216 / 0,216 / 0,218 |  |  |
| Dauer p50 (ms) | 0,265 / 0,265 / 0,270 |  | 0,195 / 0,195 / 0,200 |  |  |
| Dauer p99 (ms) | 0,640 / 0,640 / 0,645 → 6 % | ✅ | 0,513 / 0,510 / 0,530 → 5 % | ✅ | < 50 % des Puffers |
| Dauer max (ms, schlechtester Lauf) | 0,812 → 7 % | ✅ | 0,636 → 5 % | ✅ | < 100 % (kein Überlauf) |
| Überläufe (Dauer > Puffer) / verspätet (> 1,5 Puffer Abstand) | 0 / 0 von 16 033 | ✅ | 0 / 0 von 16 035 | ✅ | 0 |
| cpal-Meldungen „underrun/overrun“ beim Abspielen | 0 | ✅ | 0 | ✅ | 0 |
| Callback im Stand p50 / p99 (ms, Mittel) | 0,187 / 0,342 |  | 0,005 / 0,217 |  |  |

**Audio-Callback, Salamander, Bohemian alle Stimmen**

| Messung | Vorher (nachher-98390fe) | | Nachher (t2-all) | | Budget |
|---|---|---|---|---|---|
| Puffer | 512 Frames = 11,61 ms |  | 512 Frames = 11,61 ms |  |  |
| Dauer Mittel (ms) | 0,399 / 0,404 / 0,408 |  | 0,320 / 0,316 / 0,331 |  |  |
| Dauer p50 (ms) | 0,362 / 0,370 / 0,370 |  | 0,288 / 0,285 / 0,300 |  |  |
| Dauer p99 (ms) | 0,847 / 0,850 / 0,860 → 7 % | ✅ | 0,702 / 0,700 / 0,710 → 6 % | ✅ | < 50 % des Puffers |
| Dauer max (ms, schlechtester Lauf) | 1,002 → 9 % | ✅ | 0,852 → 7 % | ✅ | < 100 % (kein Überlauf) |
| Überläufe (Dauer > Puffer) / verspätet (> 1,5 Puffer Abstand) | 0 / 0 von 16 035 | ✅ | 0 / 0 von 16 041 | ✅ | 0 |
| cpal-Meldungen „underrun/overrun“ beim Abspielen | 0 | ✅ | 0 | ✅ | 0 |
| Callback im Stand p50 / p99 (ms, Mittel) | 0,160 / 0,592 |  | 0,005 / 0,398 |  |  |

**Audio**

| Messung | Vorher (nachher-98390fe) | | Nachher (t2-all) | | Budget |
|---|---|---|---|---|---|
| cpal-Meldungen „underrun/overrun“ insgesamt (alle Läufe) | 9 |  | 9 |  |  |

**Frames im Fenster (update + encode, Wiedergabe)**

| Messung | Vorher (nachher-98390fe) | | Nachher (t2-all) | | Budget |
|---|---|---|---|---|---|
| GeneralUser: Mittel / p50 / p95 (ms) | 3,83 / 3,90 / 4,43 | ❌ | 2,48 / 2,39 / 3,44 | ✅ | < 4 ms (½ Frame bei 120 Hz) |
| GeneralUser: p99 / max (ms) | 4,73 / 6,87 | ✅ | 3,80 / 8,96 | ✅ | < 8,3 ms (1 Frame bei 120 Hz) |
| GeneralUser: Frames mit View-Neubau (Abschnittswechsel) pro Lauf · p50 / max (ms) | – |  | 15 · 6,16 / 7,71 | ✅ | < 16,7 ms (1 Bild bei 60 Hz) |
| Salamander: Mittel / p50 / p95 (ms) | 4,01 / 4,11 / 4,64 | ❌ | 2,61 / 2,54 / 3,58 | ✅ | < 4 ms (½ Frame bei 120 Hz) |
| Salamander: p99 / max (ms) | 4,95 / 8,30 | ✅ | 3,97 / 8,31 | ✅ | < 8,3 ms (1 Frame bei 120 Hz) |
| Salamander: Frames mit View-Neubau (Abschnittswechsel) pro Lauf · p50 / max (ms) | – |  | 15 · 6,79 / 8,31 | ✅ | < 16,7 ms (1 Bild bei 60 Hz) |
| Bilder pro Sekunde (GeneralUser) | 97 / 101 / 101 |  | 60 / 60 / 60 |  |  |

**Frame-Zeit headless (wie bisher)**

| Messung | Vorher (nachher-98390fe) | | Nachher (t2-all) | | Budget |
|---|---|---|---|---|---|
| `--scene playing --at 30`, 1440×900: Mittel / p50 / p95 (ms, Mittel über 3 Läufe) | 1,330 / 1,305 / 1,408 | ✅ | 0,317 / 0,298 / 0,356 | ✅ | < 4 ms |
| p99 (ms) · Instanzen · Layout-Knoten | 1,609 · 1 046 · 23 |  | 0,636 · 1 046 · 1 135 |  |  |

**CPU**

| Messung | Vorher (nachher-98390fe) | | Nachher (t2-all) | | Budget |
|---|---|---|---|---|---|
| Wiedergabe GeneralUser, ganzer Prozess (% eines Kerns) | 43,9 / 44,9 / 44,9 | ❌ | 25,4 / 25,1 / 26,2 | ✅ | < 30 % |
| Display-Clock-Thread, Wiedergabe GeneralUser (% eines Kerns · Ticks/s) | 0,093 / 0,095 / 0,095 · 92 | ✅ | 0,224 / 0,221 / 0,229 · 91 | ✅ | < 1 % |
| Wiedergabe Salamander, ganzer Prozess (% eines Kerns) | 45,0 / 44,5 / 46,7 | ❌ | 27,1 / 27,0 / 27,4 | ✅ | < 30 % |
| Display-Clock-Thread, Wiedergabe Salamander (% eines Kerns · Ticks/s) | 0,096 / 0,095 / 0,098 · 88 | ✅ | 0,267 / 0,266 / 0,284 · 91 | ✅ | < 1 % |
| Ruhe: pausiert, Fenster offen, Ton an (%) | 1,84 / 1,83 / 1,87 | ❌ | 0,22 / 0,23 / 0,23 | ✅ | < 1 % |
| Ruhe: Display-Clock (%) · gezeichnete Bilder | 0,000 / 0,000 / 0,000 · 0 |  | 0,000 / 0,000 / 0,000 · 0 |  |  |

**Speicher (Physical footprint, MB)**

| Messung | Vorher (nachher-98390fe) | | Nachher (t2-all) | | Budget |
|---|---|---|---|---|---|
| nach Start (Startbildschirm, ohne SoundFont) | 63 / 63 / 63 | ✅ | 63 / 63 / 63 | ✅ | < 100 MB |
| Bohemian + GeneralUser (32 MB Datei) | 107 / 107 / 107 | ✅ | 103 / 103 / 103 | ✅ | < 200 MB |
| Bohemian + Salamander (1208 MB Datei) | 1434 / 1434 / 1434 | ✅ | 1331 / 1331 / 1331 | ✅ | < Datei + 300 MB |
| Spitze bis vor dem Wechsel (vmmap peak) | 228 / 228 / 230 |  | 185 / 185 / 185 |  |  |
| Spitze beim Wechsel GeneralUser → Salamander (vmmap peak) · über dem Stand danach | 1434 / 1434 / 1434 · 0 | ✅ | 1434 / 1434 / 1434 · 102 | ✅ | < 150 MB über dem Stand danach |
| RSS-Maximum während des Wechsels (ps, alle 50 ms) | 1226 / 1361 / 1376 |  | 987 / 884 / 1357 |  |  |

**Zeiten (ms)**

| Messung | Vorher (nachher-98390fe) | | Nachher (t2-all) | | Budget |
|---|---|---|---|---|---|
| Start bis erstes Bild, Startbildschirm (in der App ab `main` · ab Prozessstart) | 242 / 133 / 714 · 256 / 146 / 726 | ❌ | 243 / 125 / 699 · 255 / 139 / 711 | ❌ | < 500 ms |
| Start bis erstes Bild, mit `--song` Bohemian (ab `main` · ab Prozessstart) | 319 / 129 / 702 · 327 / 135 / 711 | ❌ | 325 / 129 / 718 · 335 / 138 / 729 | ❌ | < 500 ms |
| Start bis Ton bereit (GeneralUser, ab `main`) | 382 / 194 / 763 | ✅ | 394 / 198 / 789 | ✅ | < 1 s |
| SoundFont laden GeneralUser: lesen · Synth + Stream | 9,8 / 7,1 / 16,1 · 66,7 / 56,4 / 88,6 | ✅ | 9,3 / 6,2 / 15,7 · 69,3 / 54,7 / 100,5 | ✅ | < 300 ms |
| SoundFont laden Salamander: lesen · Synth + Stream | 338 / 267 / 482 · 4,6 / 4,4 / 5,2 | ✅ | 337 / 317 / 468 · 4,8 / 4,0 / 7,2 | ✅ | < 3 s |

**Song öffnen: Bohemian (5925 Noten), ms**

| Messung | Vorher (nachher-98390fe) | | Nachher (t2-all) | | Budget |
|---|---|---|---|---|---|
| Datei lesen | 0,175 / 0,159 / 0,293 |  | 0,252 / 0,264 / 0,477 |  |  |
| MIDI parsen (midly) | 0,270 / 0,204 / 0,545 |  | 0,332 / 0,289 / 0,512 |  |  |
| Song bauen (Paarung, Tempo, Stimmen, Raster, Tonart) | 1,888 / 1,833 / 3,475 |  | 2,073 / 1,912 / 3,444 |  |  |
| Hände trennen | 1,803 / 1,649 / 2,687 |  | 1,846 / 1,610 / 2,920 |  |  |
| Hash (SHA-256) | 0,033 / 0,032 / 0,045 |  | 0,031 / 0,029 / 0,045 |  |  |
| Akkorde | 0,582 / 0,591 / 0,700 |  | 0,554 / 0,570 / 0,623 |  |  |
| View-Daten (Timeline, Roll-Noten, Live-Ziele) | 0,386 / 0,382 / 0,664 |  | 0,314 / 0,319 / 0,432 |  |  |
| alte Uhr/Stream ablösen + Laden starten | 44,234 / 44,381 / 50,215 |  | 0,057 / 0,054 / 0,077 |  |  |
| Bibliothek (alter Song, Eintrag) | 0,007 / 0,007 / 0,012 |  | 0,008 / 0,007 / 0,012 |  |  |
| Zuletzt geöffnet + Menü | 0,116 / 0,098 / 0,203 |  | 0,072 / 0,071 / 0,117 |  |  |
| Summe im UI-Thread | 49,542 / 48,834 / 57,141 | ✅ | 5,586 / 5,117 / 8,323 | ✅ | < 100 ms |
| nächstes Bild (update + encode) | 72,956 / 72,710 / 80,384 |  | 15,844 / 15,941 / 18,606 |  |  |
| bis spielbereit (neuer Stream, Ton) | 76,450 / 75,661 / 83,798 | ✅ | 40,548 / 29,251 / 66,206 | ✅ | < 200 ms |

## Einschätzung nach Teil 2
- **Alle Budgets bis auf „Start bis erstes Bild“ sind eingehalten.** CPU beim Abspielen 45 → 25–27 % (Budget jetzt < 30 %, siehe *Budgets*), Frame p95 4,4–4,6 → 3,4–3,6 ms, Ruhe-CPU 1,84 → 0,22 %, Song öffnen im UI-Thread 50 → 6 ms (das nächste Bild 73 → 16 ms, weil nur der Ausschnitt gebaut wird; bis spielbereit 76 → 41 ms).
- **Spitze beim Abschnittswechsel:** 15 Neubauten pro Minute, p50 6,2–6,8 ms, max 7,7 / 8,3 ms (GeneralUser / Salamander). Bei 60 Hz bleiben pro Bild 16,7 ms, es fällt also kein Bild aus (gemessen exakt 60 Bilder/s); p99 aller Frames 3,8–4,0 ms. Würde die Wiedergabe wieder mit 120 Hz laufen, läge die Spitze am Rand eines Bildes. Hebel, falls nötig: die Roll auf `El::virtual_items` umstellen ([#997](https://github.com/anomalyco/rune/issues/997)); dann läuft `view` beim Abschnittswechsel gar nicht, nur die neuen Noten werden gebaut.
- **Was bleibt:** ~21 % fester Preis pro Bild bei 60 Hz in Rune/macOS (ohne Noten), dazu ~3 % Audio. Weiter nach unten nur mit Rune oder einer niedrigeren Bildrate.
- **Display-Clock:** 0,09 → 0,22–0,27 % (unter 1 %), bei gleich vielen Ticks (~91/s) und unverändertem Code. Vermutlich taktet der Kern bei geringerer Gesamtlast niedriger oder der Thread läuft auf einem Effizienzkern; nicht untersucht.
- **Start bis erstes Bild** (p95 ~700 ms ❌): unverändert, nur dokumentiert ([[rune-notes]]), beim nächsten Bump erneut messen.

## Teil 3: Roll über `El::virtual_items` (2026-12-20)
Der eigene Neubau an Abschnittsgrenzen ist ersetzt ([[0003-zeitachse-live-bindings]], Nachtrag Teil 3): Die Roll-Ebene bekommt ihre Noten über `El::virtual_items`, Rune tauscht beim Abschnittswechsel nur die Items, `view` läuft beim Abspielen nie. Gemessen: `t2-all` (Binary `mypiano-t2`, Stand nach Teil 2) gegen `t3-nachher` (`mypiano-t3`), beide Rune `98390fe`, dazu `t3-120hz` (wie `t3-nachher`, aber ohne `ambient_fps`-Deckel). Frames mit Ausschnittswechsel erkennt das Skript jetzt an `vb` (View-Neubau) oder `rw` (`perf::roll_switched`, Remount).

Direkt vor `t3-nachher` lief noch einmal `t3-vorher` mit der Binary aus Teil 2. Ein Lauf darin war gestört (im Mittel 40 statt 60 Bilder/s, Ruhe-CPU bis 8,9 %, wohl Fenster verdeckt oder System beschäftigt). Die Tabelle vergleicht deshalb mit `t2-all`; die ungestörten Werte von `t3-vorher` stimmen damit überein (Abschnittswechsel p50 6,5–6,7 ms, CPU ~25 %).

### Vorher/Nachher (`t2-all` → `t3-nachher`)

- **t2-all**: Commit `535b03d`, Rune `98390fe`, 2026-12-20 11:12, 3 Hauptläufe, 5 Starts, 5× öffnen pro Lauf, 60 s Wiedergabe, 30 s Ruhe
- **t3-nachher**: Commit `c506a3a`, Rune `98390fe`, 2026-12-20 11:55, 3 Hauptläufe, 5 Starts, 5× öffnen pro Lauf, 60 s Wiedergabe, 30 s Ruhe

Werte: Mittel / p50 / p95 über die Läufe (bei Frames und Song öffnen über alle Einzelwerte). Budget: ✅ eingehalten, ❌ verletzt (geprüft wird der p95-Wert bzw. das Maximum).


**Audio-Callback, GeneralUser GS, Bohemian alle Stimmen**

| Messung | Vorher (t2-all) | | Nachher (t3-nachher) | | Budget |
|---|---|---|---|---|---|
| Puffer | 512 Frames = 11,61 ms |  | 512 Frames = 11,61 ms |  |  |
| Dauer Mittel (ms) | 0,216 / 0,216 / 0,218 |  | 0,234 / 0,234 / 0,237 |  |  |
| Dauer p50 (ms) | 0,195 / 0,195 / 0,200 |  | 0,205 / 0,205 / 0,210 |  |  |
| Dauer p99 (ms) | 0,513 / 0,510 / 0,530 → 5 % | ✅ | 0,543 / 0,540 / 0,550 → 5 % | ✅ | < 50 % des Puffers |
| Dauer max (ms, schlechtester Lauf) | 0,636 → 5 % | ✅ | 0,648 → 6 % | ✅ | < 100 % (kein Überlauf) |
| Überläufe (Dauer > Puffer) / verspätet (> 1,5 Puffer Abstand) | 0 / 0 von 16 035 | ✅ | 0 / 0 von 16 035 | ✅ | 0 |
| cpal-Meldungen „underrun/overrun“ beim Abspielen | 0 | ✅ | 0 | ✅ | 0 |
| Callback im Stand p50 / p99 (ms, Mittel) | 0,005 / 0,217 |  | 0,005 / 0,268 |  |  |

**Audio-Callback, Salamander, Bohemian alle Stimmen**

| Messung | Vorher (t2-all) | | Nachher (t3-nachher) | | Budget |
|---|---|---|---|---|---|
| Puffer | 512 Frames = 11,61 ms |  | 512 Frames = 11,61 ms |  |  |
| Dauer Mittel (ms) | 0,320 / 0,316 / 0,331 |  | 0,353 / 0,353 / 0,355 |  |  |
| Dauer p50 (ms) | 0,288 / 0,285 / 0,300 |  | 0,313 / 0,315 / 0,315 |  |  |
| Dauer p99 (ms) | 0,702 / 0,700 / 0,710 → 6 % | ✅ | 0,745 / 0,745 / 0,750 → 6 % | ✅ | < 50 % des Puffers |
| Dauer max (ms, schlechtester Lauf) | 0,852 → 7 % | ✅ | 0,926 → 8 % | ✅ | < 100 % (kein Überlauf) |
| Überläufe (Dauer > Puffer) / verspätet (> 1,5 Puffer Abstand) | 0 / 0 von 16 041 | ✅ | 0 / 0 von 16 043 | ✅ | 0 |
| cpal-Meldungen „underrun/overrun“ beim Abspielen | 0 | ✅ | 0 | ✅ | 0 |
| Callback im Stand p50 / p99 (ms, Mittel) | 0,005 / 0,398 |  | 0,005 / 0,452 |  |  |

**Audio**

| Messung | Vorher (t2-all) | | Nachher (t3-nachher) | | Budget |
|---|---|---|---|---|---|
| cpal-Meldungen „underrun/overrun“ insgesamt (alle Läufe) | 9 |  | 9 |  |  |

**Frames im Fenster (update + encode, Wiedergabe)**

| Messung | Vorher (t2-all) | | Nachher (t3-nachher) | | Budget |
|---|---|---|---|---|---|
| GeneralUser: Mittel / p50 / p95 (ms) | 2,48 / 2,39 / 3,44 | ✅ | 2,63 / 2,77 / 3,54 | ✅ | < 4 ms (½ Frame bei 120 Hz) |
| GeneralUser: p99 / max (ms) | 3,80 / 8,96 | ✅ | 3,81 / 8,56 | ✅ | < 8,3 ms (1 Frame bei 120 Hz) |
| GeneralUser: Frames mit Ausschnittswechsel (Neubau bzw. Remount) pro Lauf · p50 / max (ms) | 15 · 6,16 / 7,71 | ✅ | 15 · 3,98 / 5,13 | ✅ | < 16,7 ms (1 Bild bei 60 Hz) |
| Salamander: Mittel / p50 / p95 (ms) | 2,61 / 2,54 / 3,58 | ✅ | 2,63 / 2,44 / 3,74 | ✅ | < 4 ms (½ Frame bei 120 Hz) |
| Salamander: p99 / max (ms) | 3,97 / 8,31 | ✅ | 3,99 / 5,32 | ✅ | < 8,3 ms (1 Frame bei 120 Hz) |
| Salamander: Frames mit Ausschnittswechsel (Neubau bzw. Remount) pro Lauf · p50 / max (ms) | 15 · 6,79 / 8,31 | ✅ | 15 · 3,62 / 5,32 | ✅ | < 16,7 ms (1 Bild bei 60 Hz) |
| Bilder pro Sekunde (GeneralUser) | 60 / 60 / 60 |  | 60 / 60 / 60 |  |  |

**Frame-Zeit headless (wie bisher)**

| Messung | Vorher (t2-all) | | Nachher (t3-nachher) | | Budget |
|---|---|---|---|---|---|
| `--scene playing --at 30`, 1440×900: Mittel / p50 / p95 (ms, Mittel über 3 Läufe) | 0,317 / 0,298 / 0,356 | ✅ | 0,303 / 0,290 / 0,346 | ✅ | < 4 ms |
| p99 (ms) · Instanzen · Layout-Knoten | 0,636 · 1 046 · 1 135 |  | 0,692 · 1 046 · 1 135 |  |  |

**CPU**

| Messung | Vorher (t2-all) | | Nachher (t3-nachher) | | Budget |
|---|---|---|---|---|---|
| Wiedergabe GeneralUser, ganzer Prozess (% eines Kerns) | 25,4 / 25,1 / 26,2 | ✅ | 24,0 / 23,9 / 24,2 | ✅ | < 30 % |
| Display-Clock-Thread, Wiedergabe GeneralUser (% eines Kerns · Ticks/s) | 0,224 / 0,221 / 0,229 · 91 | ✅ | 0,160 / 0,158 / 0,167 · 91 | ✅ | < 1 % |
| Wiedergabe Salamander, ganzer Prozess (% eines Kerns) | 27,1 / 27,0 / 27,4 | ✅ | 24,8 / 24,8 / 24,9 | ✅ | < 30 % |
| Display-Clock-Thread, Wiedergabe Salamander (% eines Kerns · Ticks/s) | 0,267 / 0,266 / 0,284 · 91 | ✅ | 0,197 / 0,199 / 0,200 · 87 | ✅ | < 1 % |
| Ruhe: pausiert, Fenster offen, Ton an (%) | 0,22 / 0,23 / 0,23 | ✅ | 0,14 / 0,13 / 0,17 | ✅ | < 1 % |
| Ruhe: Display-Clock (%) · gezeichnete Bilder | 0,000 / 0,000 / 0,000 · 0 |  | 0,000 / 0,000 / 0,000 · 0 |  |  |

**Speicher (Physical footprint, MB)**

| Messung | Vorher (t2-all) | | Nachher (t3-nachher) | | Budget |
|---|---|---|---|---|---|
| nach Start (Startbildschirm, ohne SoundFont) | 63 / 63 / 63 | ✅ | 63 / 63 / 63 | ✅ | < 100 MB |
| Bohemian + GeneralUser (32 MB Datei) | 103 / 103 / 103 | ✅ | 103 / 103 / 103 | ✅ | < 200 MB |
| Bohemian + Salamander (1208 MB Datei) | 1331 / 1331 / 1331 | ✅ | 1331 / 1331 / 1331 | ✅ | < Datei + 300 MB |
| Spitze bis vor dem Wechsel (vmmap peak) | 185 / 185 / 185 |  | 183 / 183 / 184 |  |  |
| Spitze beim Wechsel GeneralUser → Salamander (vmmap peak) · über dem Stand danach | 1434 / 1434 / 1434 · 102 | ✅ | 1434 / 1434 / 1434 · 102 | ✅ | < 150 MB über dem Stand danach |
| RSS-Maximum während des Wechsels (ps, alle 50 ms) | 987 / 884 / 1357 |  | 1168 / 1189 / 1215 |  |  |

**Zeiten (ms)**

| Messung | Vorher (t2-all) | | Nachher (t3-nachher) | | Budget |
|---|---|---|---|---|---|
| Start bis erstes Bild, Startbildschirm (in der App ab `main` · ab Prozessstart) | 243 / 125 / 699 · 255 / 139 / 711 | ❌ | 238 / 127 / 714 · 249 / 140 / 726 | ❌ | < 500 ms |
| Start bis erstes Bild, mit `--song` Bohemian (ab `main` · ab Prozessstart) | 325 / 129 / 718 · 335 / 138 / 729 | ❌ | 313 / 126 / 702 · 322 / 135 / 709 | ❌ | < 500 ms |
| Start bis Ton bereit (GeneralUser, ab `main`) | 394 / 198 / 789 | ✅ | 370 / 181 / 755 | ✅ | < 1 s |
| SoundFont laden GeneralUser: lesen · Synth + Stream | 9,3 / 6,2 / 15,7 · 69,3 / 54,7 / 100,5 | ✅ | 9,0 / 6,5 / 14,4 · 66,1 / 52,1 / 95,0 | ✅ | < 300 ms |
| SoundFont laden Salamander: lesen · Synth + Stream | 337 / 317 / 468 · 4,8 / 4,0 / 7,2 | ✅ | 275 / 270 / 318 · 4,5 / 4,5 / 4,6 | ✅ | < 3 s |

**Song öffnen: Bohemian (5925 Noten), ms**

| Messung | Vorher (t2-all) | | Nachher (t3-nachher) | | Budget |
|---|---|---|---|---|---|
| Datei lesen | 0,252 / 0,264 / 0,477 |  | 0,236 / 0,252 / 0,366 |  |  |
| MIDI parsen (midly) | 0,332 / 0,289 / 0,512 |  | 0,440 / 0,460 / 0,494 |  |  |
| Song bauen (Paarung, Tempo, Stimmen, Raster, Tonart) | 2,073 / 1,912 / 3,444 |  | 2,752 / 2,850 / 3,436 |  |  |
| Hände trennen | 1,846 / 1,610 / 2,920 |  | 1,912 / 1,830 / 2,932 |  |  |
| Hash (SHA-256) | 0,031 / 0,029 / 0,045 |  | 0,031 / 0,031 / 0,037 |  |  |
| Akkorde | 0,554 / 0,570 / 0,623 |  | 0,567 / 0,567 / 0,656 |  |  |
| View-Daten (Timeline, Roll-Noten, Live-Ziele) | 0,314 / 0,319 / 0,432 |  | 0,341 / 0,343 / 0,388 |  |  |
| alte Uhr/Stream ablösen + Laden starten | 0,057 / 0,054 / 0,077 |  | 0,065 / 0,065 / 0,082 |  |  |
| Bibliothek (alter Song, Eintrag) | 0,008 / 0,007 / 0,012 |  | 0,006 / 0,006 / 0,013 |  |  |
| Zuletzt geöffnet + Menü | 0,072 / 0,071 / 0,117 |  | 0,069 / 0,071 / 0,102 |  |  |
| Summe im UI-Thread | 5,586 / 5,117 / 8,323 | ✅ | 6,465 / 6,319 / 8,224 | ✅ | < 100 ms |
| nächstes Bild (update + encode) | 15,844 / 15,941 / 18,606 |  | 16,345 / 16,212 / 18,448 |  |  |
| bis spielbereit (neuer Stream, Ton) | 40,548 / 29,251 / 66,206 | ✅ | 42,822 / 33,006 / 63,069 | ✅ | < 200 ms |

### 120 Hz (ohne `ambient_fps`-Deckel, `t3-120hz`)

| Messung | 60 Hz (`t3-nachher`) | ohne Deckel (`t3-120hz`) | Budget |
|---|---|---|---|
| Bilder pro Sekunde (GeneralUser) · Mittel / p50 / p95 | 60 / 60 / 60 | 96 / 94 / 103 | |
| CPU Wiedergabe GeneralUser (% eines Kerns, Mittel / p50 / p95) | 24,0 / 23,9 / 24,2 | 32,4 / 30,8 / 35,8 ❌ | < 30 % |
| CPU Wiedergabe Salamander | 24,8 / 24,8 / 24,9 | 35,6 / 36,6 / 37,3 ❌ | < 30 % |
| Frame p95 GeneralUser / Salamander (ms) | 3,54 / 3,74 | 3,51 / 3,72 ✅ | < 4 ms |
| Frame p99 GeneralUser / Salamander (ms) | 3,81 / 3,99 | 4,49 / 4,41 ✅ | < 8,3 ms |
| Frame max GeneralUser / Salamander (ms) | 8,56 / 5,32 | 8,49 / 5,95 | |
| Ausschnittswechsel p50 / max GeneralUser (ms) | 3,98 / 5,13 | 2,99 / 4,88 ✅ | < 16,7 ms (bei 120 Hz: 8,3 ms) |
| Ausschnittswechsel p50 / max Salamander (ms) | 3,62 / 5,32 | 3,30 / 5,95 ✅ | |
| Ruhe-CPU (%) | 0,14 | 0,14 | < 1 % |

## Einschätzung nach Teil 3
- **`view` läuft beim Abspielen nie** (Test `frames_without_rebuild` über Abschnitte, Seek, Loop, Vorzähler, Tempo und Ziehen; in jedem Frame sind die Noten zur Position gemountet, also nie ein leeres Bild).
- **Spitze beim Ausschnittswechsel halbiert:** p50 6,2–6,8 → 3,6–4,0 ms, max 7,7 / 8,3 → 5,1 / 5,3 ms (GeneralUser / Salamander). Ein Wechsel kostet damit weniger als ein Frame-Budget bei 120 Hz (8,3 ms). Ein `mount_budget` (Noten über mehrere Frames verteilen) ist nicht nötig.
- **CPU beim Abspielen** 25,4 / 27,1 → 24,0 / 24,8 %, Ruhe 0,22 → 0,14 %; Frame p95/p99 unverändert (3,5–3,7 / 3,8–4,0 ms). Das Maximum aller Frames (8,6 ms bei GeneralUser) ist kein Ausschnittswechsel, sondern ein einzelner Ausreißer, wie schon in Teil 2 (9,0 ms).
- **120 Hz:** Ohne Deckel zeichnet das Fenster im Mittel ~96 Bilder/s (nicht volle 120). Die Frame-Budgets hielten (p95 3,5–3,7 ms, p99 4,4–4,5 ms, Ausschnittswechsel max 4,9–6,0 ms < 8,3 ms), **das CPU-Budget nicht**: 31–37 % statt < 30 %. Der Grund ist wie in Teil 2 der feste Preis pro Bild, nicht die Roll. 120 Hz läge also nur mit einem höheren CPU-Budget (~40 %) im Rahmen.
- **Entscheidung: bei 60 Hz bleiben** (`PLAYBACK_FPS`). Die Roll bewegt sich mit 110 px/s, bei 60 Hz also ~1,8 px pro Bild (bei 100 % Tempo, langsamer entsprechend weniger). Mehr als 60 Hz ist bei so kleinen Schritten nicht sichtbar, kostet aber ~10 Punkte CPU (24–25 → 32–36 %).


## Rune-Bump `98390fe` → `080b627` (2026-12-23)
1149 Commits, keine API-Anpassungen. Vorher/Nachher direkt nacheinander mit den gesicherten Binaries (`target/perf-bin/mypiano-98390fe`, `…-080b627`), gleicher Commit `e3a89de`, Bildschirm entsperrt.

### Vorher/Nachher (`bump-vorher-98390fe` → `bump-nachher-080b627`, je 3 Läufe)

**Audio-Callback, GeneralUser GS, Bohemian alle Stimmen**

| Messung | Vorher (bump-vorher-98390fe) | | Nachher (bump-nachher-080b627) | | Budget |
|---|---|---|---|---|---|
| Puffer | 512 Frames = 11,61 ms |  | 512 Frames = 11,61 ms |  |  |
| Dauer Mittel (ms) | 0,218 / 0,244 / 0,255 |  | 0,251 / 0,252 / 0,253 |  |  |
| Dauer p50 (ms) | 0,203 / 0,220 / 0,240 |  | 0,232 / 0,235 / 0,235 |  |  |
| Dauer p99 (ms) | 0,518 / 0,560 / 0,570 → 5 % | ✅ | 0,532 / 0,535 / 0,535 → 5 % | ✅ | < 50 % des Puffers |
| Dauer max (ms, schlechtester Lauf) | 0,652 → 6 % | ✅ | 0,675 → 6 % | ✅ | < 100 % (kein Überlauf) |
| Überläufe (Dauer > Puffer) / verspätet (> 1,5 Puffer Abstand) | 0 / 1 von 13 820 | ✅ | 0 / 0 von 16 037 | ✅ | 0 |
| cpal-Meldungen „underrun/overrun“ beim Abspielen | 0 | ✅ | 0 | ✅ | 0 |
| Callback im Stand p50 / p99 (ms, Mittel) | 0,005 / 0,232 |  | 0,005 / 0,277 |  |  |

**Audio-Callback, Salamander, Bohemian alle Stimmen**

| Messung | Vorher (bump-vorher-98390fe) | | Nachher (bump-nachher-080b627) | | Budget |
|---|---|---|---|---|---|
| Puffer | 512 Frames = 11,61 ms |  | 512 Frames = 11,61 ms |  |  |
| Dauer Mittel (ms) | 0,356 / 0,358 / 0,360 |  | 0,345 / 0,344 / 0,347 |  |  |
| Dauer p50 (ms) | 0,325 / 0,325 / 0,330 |  | 0,312 / 0,310 / 0,315 |  |  |
| Dauer p99 (ms) | 0,743 / 0,740 / 0,750 → 6 % | ✅ | 0,725 / 0,725 / 0,730 → 6 % | ✅ | < 50 % des Puffers |
| Dauer max (ms, schlechtester Lauf) | 0,869 → 7 % | ✅ | 0,841 → 7 % | ✅ | < 100 % (kein Überlauf) |
| Überläufe (Dauer > Puffer) / verspätet (> 1,5 Puffer Abstand) | 0 / 0 von 16 041 | ✅ | 0 / 0 von 16 041 | ✅ | 0 |
| cpal-Meldungen „underrun/overrun“ beim Abspielen | 0 | ✅ | 0 | ✅ | 0 |
| Callback im Stand p50 / p99 (ms, Mittel) | 0,005 / 0,472 |  | 0,005 / 0,467 |  |  |

**Audio**

| Messung | Vorher (bump-vorher-98390fe) | | Nachher (bump-nachher-080b627) | | Budget |
|---|---|---|---|---|---|
| cpal-Meldungen „underrun/overrun“ insgesamt (alle Läufe) | 9 |  | 9 |  |  |

**Frames im Fenster (update + encode, Wiedergabe)**

| Messung | Vorher (bump-vorher-98390fe) | | Nachher (bump-nachher-080b627) | | Budget |
|---|---|---|---|---|---|
| GeneralUser: Mittel / p50 / p95 (ms) | 2,56 / 2,58 / 3,65 | ✅ | 2,76 / 2,85 / 3,39 | ✅ | < 4 ms (½ Frame bei 120 Hz) |
| GeneralUser: p99 / max (ms) | 4,10 / 8,35 | ✅ | 3,73 / 6,90 | ✅ | < 8,3 ms (1 Frame bei 120 Hz) |
| GeneralUser: Frames mit Ausschnittswechsel (Neubau bzw. Remount) pro Lauf · p50 / max (ms) | 11 · 3,80 / 5,22 | ✅ | 15 · 5,00 / 6,16 | ✅ | < 16,7 ms (1 Bild bei 60 Hz) |
| Salamander: Mittel / p50 / p95 (ms) | 2,49 / 2,29 / 3,54 | ✅ | 2,98 / 3,07 / 3,59 | ✅ | < 4 ms (½ Frame bei 120 Hz) |
| Salamander: p99 / max (ms) | 3,83 / 7,26 | ✅ | 3,87 / 7,28 | ✅ | < 8,3 ms (1 Frame bei 120 Hz) |
| Salamander: Frames mit Ausschnittswechsel (Neubau bzw. Remount) pro Lauf · p50 / max (ms) | 15 · 3,66 / 7,26 | ✅ | 16 · 4,89 / 7,28 | ✅ | < 16,7 ms (1 Bild bei 60 Hz) |
| Bilder pro Sekunde (GeneralUser) | 40 / 59 / 61 |  | 60 / 60 / 60 |  |  |

**Frame-Zeit headless (wie bisher)**

| Messung | Vorher (bump-vorher-98390fe) | | Nachher (bump-nachher-080b627) | | Budget |
|---|---|---|---|---|---|
| `--scene playing --at 30`, 1440×900: Mittel / p50 / p95 (ms, Mittel über 3 Läufe) | 0,297 / 0,286 / 0,335 | ✅ | 0,249 / 0,248 / 0,283 | ✅ | < 4 ms |
| p99 (ms) · Instanzen · Layout-Knoten | 0,730 · 1 046 · 1 135 |  | 0,443 · 1 046 · 1 135 |  |  |

**CPU**

| Messung | Vorher (bump-vorher-98390fe) | | Nachher (bump-nachher-080b627) | | Budget |
|---|---|---|---|---|---|
| Wiedergabe GeneralUser, ganzer Prozess (% eines Kerns) | 16,3 / 24,3 / 24,6 | ✅ | 26,2 / 26,3 / 26,3 | ✅ | < 30 % |
| Display-Clock-Thread, Wiedergabe GeneralUser (% eines Kerns · Ticks/s) | 0,125 / 0,179 / 0,191 · 66 | ✅ | 0,204 / 0,202 / 0,208 · 95 | ✅ | < 1 % |
| Wiedergabe Salamander, ganzer Prozess (% eines Kerns) | 23,1 / 24,3 / 26,0 | ✅ | 27,5 / 27,6 / 27,6 | ✅ | < 30 % |
| Display-Clock-Thread, Wiedergabe Salamander (% eines Kerns · Ticks/s) | 0,233 / 0,218 / 0,264 · 100 | ✅ | 0,203 / 0,202 / 0,223 · 95 | ✅ | < 1 % |
| Ruhe: pausiert, Fenster offen, Ton an (%) | 4,48 / 0,23 / 13,00 | ❌ | 0,14 / 0,13 / 0,17 | ✅ | < 1 % |
| Ruhe: Display-Clock (%) · gezeichnete Bilder | 0,061 / 0,000 / 0,184 · 347 |  | 0,000 / 0,000 / 0,000 · 0 |  |  |

**Speicher (Physical footprint, MB)**

| Messung | Vorher (bump-vorher-98390fe) | | Nachher (bump-nachher-080b627) | | Budget |
|---|---|---|---|---|---|
| nach Start (Startbildschirm, ohne SoundFont) | 63 / 63 / 63 | ✅ | 63 / 63 / 63 | ✅ | < 100 MB |
| Bohemian + GeneralUser (32 MB Datei) | 123 / 103 / 164 | ✅ | 103 / 103 / 103 | ✅ | < 200 MB |
| Bohemian + Salamander (1208 MB Datei) | 1331 / 1331 / 1331 | ✅ | 1331 / 1331 / 1331 | ✅ | < Datei + 300 MB |
| Spitze bis vor dem Wechsel (vmmap peak) | 184 / 184 / 186 |  | 180 / 180 / 180 |  |  |
| Spitze beim Wechsel GeneralUser → Salamander (vmmap peak) · über dem Stand danach | 1434 / 1434 / 1434 · 102 | ✅ | 1434 / 1434 / 1434 · 102 | ✅ | < 150 MB über dem Stand danach |
| RSS-Maximum während des Wechsels (ps, alle 50 ms) | 938 / 945 / 1130 |  | 1000 / 1120 / 1125 |  |  |

**Zeiten (ms)**

| Messung | Vorher (bump-vorher-98390fe) | | Nachher (bump-nachher-080b627) | | Budget |
|---|---|---|---|---|---|
| Start bis erstes Bild, Startbildschirm (in der App ab `main` · ab Prozessstart) | 229 / 121 / 683 · 243 / 135 / 694 | ❌ | 234 / 120 / 697 · 245 / 130 / 709 | ❌ | < 500 ms |
| Start bis erstes Bild, mit `--song` Bohemian (ab `main` · ab Prozessstart) | 322 / 134 / 717 · 334 / 144 / 734 | ❌ | 311 / 120 / 694 · 321 / 130 / 705 | ❌ | < 500 ms |
| Start bis Ton bereit (GeneralUser, ab `main`) | 370 / 196 / 759 | ✅ | 375 / 195 / 751 | ✅ | < 1 s |
| SoundFont laden GeneralUser: lesen · Synth + Stream | 10,6 / 7,6 / 17,5 · 68,3 / 55,3 / 95,9 | ✅ | 10,1 / 7,2 / 16,2 · 66,6 / 58,6 / 87,4 | ✅ | < 300 ms |
| SoundFont laden Salamander: lesen · Synth + Stream | 325 / 324 / 367 · 4,3 / 4,2 / 5,1 | ✅ | 264 / 258 / 326 · 4,2 / 4,0 / 4,6 | ✅ | < 3 s |

**Song öffnen: Bohemian (5925 Noten), ms**

| Messung | Vorher (bump-vorher-98390fe) | | Nachher (bump-nachher-080b627) | | Budget |
|---|---|---|---|---|---|
| Datei lesen | 0,288 / 0,284 / 0,463 |  | 0,268 / 0,287 / 0,381 |  |  |
| MIDI parsen (midly) | 0,401 / 0,454 / 0,510 |  | 0,454 / 0,474 / 0,542 |  |  |
| Song bauen (Paarung, Tempo, Stimmen, Raster, Tonart) | 2,682 / 2,745 / 3,422 |  | 2,653 / 2,653 / 3,459 |  |  |
| Hände trennen | 1,970 / 1,948 / 2,693 |  | 2,094 / 1,858 / 3,898 |  |  |
| Hash (SHA-256) | 0,035 / 0,036 / 0,045 |  | 0,035 / 0,032 / 0,073 |  |  |
| Akkorde | 0,608 / 0,581 / 0,689 |  | 0,569 / 0,565 / 0,675 |  |  |
| View-Daten (Timeline, Roll-Noten, Live-Ziele) | 0,372 / 0,367 / 0,479 |  | 0,370 / 0,367 / 0,447 |  |  |
| alte Uhr/Stream ablösen + Laden starten | 0,080 / 0,077 / 0,155 |  | 0,067 / 0,064 / 0,110 |  |  |
| Bibliothek (alter Song, Eintrag) | 0,008 / 0,007 / 0,014 |  | 0,006 / 0,006 / 0,009 |  |  |
| Zuletzt geöffnet + Menü | 0,078 / 0,077 / 0,125 |  | 0,073 / 0,079 / 0,102 |  |  |
| Summe im UI-Thread | 6,570 / 6,543 / 7,999 | ✅ | 6,636 / 6,416 / 9,206 | ✅ | < 100 ms |
| nächstes Bild (update + encode) | 17,152 / 17,099 / 18,859 |  | 18,361 / 18,307 / 21,242 |  |  |
| bis spielbereit (neuer Stream, Ton) | 52,095 / 58,695 / 66,647 | ✅ | 43,090 / 28,615 / 67,074 | ✅ | < 200 ms |


### Nachmessung CPU beim Abspielen (abwechselnd, je 2 Läufe: `cpu1-*`, `cpu2-*`)
Im Hauptlauf zeichnete die alte rev in Lauf 1 nur ~40 Bilder/s (CPU 16 %) und hatte einen Ruhe-Ausreißer (13 %); das verzerrt die Mittel. Deshalb noch zweimal abwechselnd alt/neu:

| Messung (Mittel / p50 / p95) | `98390fe` Runde 1 | `080b627` Runde 1 | `98390fe` Runde 2 | `080b627` Runde 2 | Budget |
|---|---|---|---|---|---|
| CPU Wiedergabe GeneralUser (%) | 22,6 / 21,2 / 24,0 | 25,4 / 25,0 / 25,7 | 24,0 / 23,7 / 24,4 | 25,1 / 25,1 / 25,2 | < 30 % |
| CPU Wiedergabe Salamander (%) | 24,3 / 24,3 / 24,3 | 27,2 / 26,9 / 27,4 | 24,2 / 24,1 / 24,3 | 26,5 / 26,5 / 26,6 | < 30 % |
| Bilder pro Sekunde (GeneralUser) | 56 / 53 / 60 | 60 / 60 / 60 | 60 / 60 / 60 | 60 / 60 / 60 | |
| Frame GeneralUser (ms) | 2,56 / 2,49 / 3,48 | 2,78 / 2,87 / 3,42 | 2,57 / 2,55 / 3,48 | 2,74 / 2,84 / 3,42 | p95 < 4 ms |
| Frame Salamander (ms) | 2,49 / 2,28 / 3,47 | 2,92 / 3,00 / 3,52 | 2,49 / 2,27 / 3,53 | 2,83 / 2,95 / 3,56 | p95 < 4 ms |
| Ruhe-CPU (%) | 0,17 | 0,18 | 0,17 | 0,13 | < 1 % |

### Einschätzung
- **CPU beim Abspielen +1 bis +3 Punkte** (GeneralUser ~24 → 25 %, Salamander ~24 → 26,5–27,5 %), auch in Runde 2, in der beide revs volle 60 Bilder/s zeichnen. Ein Frame kostet im Mittel/p50 +0,2–0,7 ms, p95 bleibt gleich (3,4–3,6 ms). Budget < 30 % hält, der Abstand bei Salamander schrumpft aber auf ~2,5–3,5 Punkte. Ursache nicht untersucht (Kandidaten aus dem CHANGELOG: Partial-Redraw/Damage-Planung, Loop-only-Frames). Beim nächsten Bump wieder ansehen; wird es knapp, Profil mit `sample` wie in Teil 2.
- **Gleichmäßiger:** Die neue rev hält 60 Bilder/s in jedem Lauf, die alte fiel teils darunter. Kein Überlauf im Audio-Callback, verspätete Callbacks 1 → 0.
- **Woher der CPU-Anstieg kommt:** Vermutlich zum Teil von mehr gezeichneten Bildern (alte rev im Hauptlauf 40/59/61, Runde 1 56/53/60 Bilder/s, neue immer 60), nicht von teureren Frames. Das erklärt ihn aber **nicht ganz**: In Runde 2 zeichnen beide konstant 60 Bilder/s, und die neue rev liegt trotzdem +1,1 (GeneralUser) bzw. +2,3 Punkte (Salamander) höher; Frame p50 dort +0,3–0,7 ms bei gleichem p95. Ein kleiner Teil liegt also auch im Frame selbst.
- **Ausschnittswechsel** p50 3,7–3,8 → 4,9–5,0 ms, max 5,2 / 7,3 → 6,2 / 7,3 ms: teurer, aber weit unter 16,7 ms.
- **Headless** 0,30 → 0,25 ms pro Frame (Mittel), p99 0,73 → 0,44 ms.
- **Langsame Starts unverändert:** p95 ~700 ms (Budget 500 ms) bei beiden revs, gleiche Zweiteilung ~120 ms / ~700 ms. Liegt also weiter nicht an Runes Änderungen dieses Bumps.
- Speicher, SoundFont laden, Song öffnen: gleich (Salamander lesen 325 → 264 ms, vermutlich Dateicache).

## Rune-Bump `080b627` → `af49a22` (2026-12-27)

526 Commits, keine API-Anpassungen. Vorher/Nachher direkt nacheinander mit den gesicherten Binaries: `target/perf-bin/mypiano-080b627` (gleicher Code-Stand wie vor dem Bump) und `…-af49a22`, gebaut aus dem Bump-Commit `4960151` (ohne i18n Phase a/b). Das Feld „Commit“ unten nennt nur den Stand des Messskripts. Bildschirm entsperrt, am Netzteil (30 W, Akku 13 → 22 %), vorab geprüft, dass nichts drosselt (headless p50 0,254 ms wie beim letzten Bump 0,248 ms). Die erste Messung am Bump-Tag fiel aus: Akku 7 %, die Maschine war gedrosselt.

**Neu: Frame-Pacing.** `scripts/perf.py` wertet jetzt auch die Abstände aufeinanderfolgender gezeichneter Bilder während der Wiedergabe aus (`t` der `frame`-Ereignisse aus `on_frame_encoded`, also CPU-Seite, nicht der Präsentationszeitpunkt). Ältere Läufe haben die Werte nicht; beide Binaries liefern sie, ohne App-Änderung. „Ausgelassenes Bild“ = Abstand > 25 ms (1,5 Bilder bei 60 Hz).

### Vorher/Nachher (`bump2-vorher-080b627` → `bump2-nachher-af49a22`, je 3 Läufe)

- **bump2-vorher-080b627**: Commit `0e3aba8`, Rune `080b627`, 2026-12-27 16:07, 3 Hauptläufe, 5 Starts, 5× öffnen pro Lauf, 60 s Wiedergabe, 30 s Ruhe
- **bump2-nachher-af49a22**: Commit `0e3aba8`, Rune `af49a22`, 2026-12-27 16:17, 3 Hauptläufe, 5 Starts, 5× öffnen pro Lauf, 60 s Wiedergabe, 30 s Ruhe

Werte: Mittel / p50 / p95 über die Läufe (bei Frames und Song öffnen über alle Einzelwerte). Budget: ✅ eingehalten, ❌ verletzt (geprüft wird der p95-Wert bzw. das Maximum).


**Audio-Callback, GeneralUser GS, Bohemian alle Stimmen**

| Messung | Vorher (bump2-vorher-080b627) | | Nachher (bump2-nachher-af49a22) | | Budget |
|---|---|---|---|---|---|
| Puffer | 512 Frames = 11,61 ms |  | 512 Frames = 11,61 ms |  |  |
| Dauer Mittel (ms) | 0,235 / 0,227 / 0,254 |  | 0,237 / 0,232 / 0,249 |  |  |
| Dauer p50 (ms) | 0,213 / 0,200 / 0,240 |  | 0,210 / 0,200 / 0,230 |  |  |
| Dauer p99 (ms) | 0,538 / 0,535 / 0,565 → 5 % | ✅ | 0,552 / 0,550 / 0,560 → 5 % | ✅ | < 50 % des Puffers |
| Dauer max (ms, schlechtester Lauf) | 0,642 → 6 % | ✅ | 0,670 → 6 % | ✅ | < 100 % (kein Überlauf) |
| Überläufe (Dauer > Puffer) / verspätet (> 1,5 Puffer Abstand) | 0 / 0 von 16 035 | ✅ | 0 / 0 von 16 035 | ✅ | 0 |
| cpal-Meldungen „underrun/overrun“ beim Abspielen | 0 | ✅ | 0 | ✅ | 0 |
| Callback im Stand p50 / p99 (ms, Mittel) | 0,005 / 0,270 |  | 0,005 / 0,245 |  |  |

**Audio-Callback, Salamander, Bohemian alle Stimmen**

| Messung | Vorher (bump2-vorher-080b627) | | Nachher (bump2-nachher-af49a22) | | Budget |
|---|---|---|---|---|---|
| Puffer | 512 Frames = 11,61 ms |  | 512 Frames = 11,61 ms |  |  |
| Dauer Mittel (ms) | 0,332 / 0,333 / 0,334 |  | 0,333 / 0,339 / 0,343 |  |  |
| Dauer p50 (ms) | 0,300 / 0,300 / 0,305 |  | 0,293 / 0,295 / 0,310 |  |  |
| Dauer p99 (ms) | 0,728 / 0,730 / 0,765 → 7 % | ✅ | 0,745 / 0,745 / 0,750 → 6 % | ✅ | < 50 % des Puffers |
| Dauer max (ms, schlechtester Lauf) | 0,974 → 8 % | ✅ | 1,062 → 9 % | ✅ | < 100 % (kein Überlauf) |
| Überläufe (Dauer > Puffer) / verspätet (> 1,5 Puffer Abstand) | 0 / 0 von 16 041 | ✅ | 0 / 0 von 16 040 | ✅ | 0 |
| cpal-Meldungen „underrun/overrun“ beim Abspielen | 0 | ✅ | 0 | ✅ | 0 |
| Callback im Stand p50 / p99 (ms, Mittel) | 0,005 / 0,462 |  | 0,007 / 0,470 |  |  |

**Audio**

| Messung | Vorher (bump2-vorher-080b627) | | Nachher (bump2-nachher-af49a22) | | Budget |
|---|---|---|---|---|---|
| cpal-Meldungen „underrun/overrun“ insgesamt (alle Läufe) | 9 |  | 9 |  |  |

**Frames im Fenster (update + encode, Wiedergabe)**

| Messung | Vorher (bump2-vorher-080b627) | | Nachher (bump2-nachher-af49a22) | | Budget |
|---|---|---|---|---|---|
| GeneralUser: Mittel / p50 / p95 (ms) | 2,52 / 2,66 / 3,59 | ✅ | 2,23 / 2,04 / 3,67 | ✅ | < 4 ms (½ Frame bei 120 Hz) |
| GeneralUser: p99 / max (ms) | 3,89 / 7,17 | ✅ | 3,88 / 6,36 | ✅ | < 8,3 ms (1 Frame bei 120 Hz) |
| GeneralUser: Frames mit Ausschnittswechsel (Neubau bzw. Remount) pro Lauf · p50 / max (ms) | 15 · 4,51 / 6,39 | ✅ | 15 · 3,71 / 6,36 | ✅ | < 16,7 ms (1 Bild bei 60 Hz) |
| Salamander: Mittel / p50 / p95 (ms) | 2,52 / 2,50 / 3,70 | ✅ | 2,58 / 2,35 / 3,92 | ✅ | < 4 ms (½ Frame bei 120 Hz) |
| Salamander: p99 / max (ms) | 4,04 / 6,93 | ✅ | 4,16 / 6,31 | ✅ | < 8,3 ms (1 Frame bei 120 Hz) |
| Salamander: Frames mit Ausschnittswechsel (Neubau bzw. Remount) pro Lauf · p50 / max (ms) | 15 · 4,35 / 6,93 | ✅ | 15 · 4,20 / 6,31 | ✅ | < 16,7 ms (1 Bild bei 60 Hz) |
| Bilder pro Sekunde (GeneralUser) | 60 / 60 / 60 |  | 60 / 60 / 60 |  |  |

**Frame-Pacing (Abstand gezeichneter Bilder, Wiedergabe 60 Hz)**

| Messung | Vorher (bump2-vorher-080b627) | | Nachher (bump2-nachher-af49a22) | | Budget |
|---|---|---|---|---|---|
| GeneralUser: p50 / p95 / p99 / max (ms) | 16,66 / 17,99 / 18,45 / 23,95 |  | 16,67 / 17,97 / 18,54 / 29,61 |  |  |
| GeneralUser: Abstände > 25 ms (ausgelassenes Bild, %) | 0,00 |  | 0,01 |  |  |
| Salamander: p50 / p95 / p99 / max (ms) | 16,67 / 17,87 / 18,31 / 24,28 |  | 16,67 / 18,01 / 18,51 / 25,34 |  |  |
| Salamander: Abstände > 25 ms (ausgelassenes Bild, %) | 0,00 |  | 0,01 |  |  |

**Frame-Zeit headless (wie bisher)**

| Messung | Vorher (bump2-vorher-080b627) | | Nachher (bump2-nachher-af49a22) | | Budget |
|---|---|---|---|---|---|
| `--scene playing --at 30`, 1440×900: Mittel / p50 / p95 (ms, Mittel über 3 Läufe) | 0,264 / 0,255 / 0,305 | ✅ | 0,257 / 0,245 / 0,318 | ✅ | < 4 ms |
| p99 (ms) · Instanzen · Layout-Knoten | 0,534 · 1 046 · 1 135 |  | 0,645 · 1 046 · 1 135 |  |  |

**CPU**

| Messung | Vorher (bump2-vorher-080b627) | | Nachher (bump2-nachher-af49a22) | | Budget |
|---|---|---|---|---|---|
| Wiedergabe GeneralUser, ganzer Prozess (% eines Kerns) | 24,5 / 23,5 / 26,6 | ✅ | 23,3 / 22,2 / 26,5 | ✅ | < 30 % |
| Display-Clock-Thread, Wiedergabe GeneralUser (% eines Kerns · Ticks/s) | 0,200 / 0,191 / 0,241 · 91 | ✅ | 0,281 / 0,299 / 0,302 · 92 | ✅ | < 1 % |
| Wiedergabe Salamander, ganzer Prozess (% eines Kerns) | 25,6 / 25,8 / 26,5 | ✅ | 26,9 / 28,2 / 28,2 | ✅ | < 30 % |
| Display-Clock-Thread, Wiedergabe Salamander (% eines Kerns · Ticks/s) | 0,280 / 0,264 / 0,368 · 95 | ✅ | 0,367 / 0,346 / 0,415 · 95 | ✅ | < 1 % |
| Ruhe: pausiert, Fenster offen, Ton an (%) | 0,18 / 0,17 / 0,20 | ✅ | 0,26 / 0,27 / 0,27 | ✅ | < 1 % |
| Ruhe: Display-Clock (%) · gezeichnete Bilder | 0,000 / 0,000 / 0,000 · 0 |  | 0,000 / 0,000 / 0,000 · 0 |  |  |

**Speicher (Physical footprint, MB)**

| Messung | Vorher (bump2-vorher-080b627) | | Nachher (bump2-nachher-af49a22) | | Budget |
|---|---|---|---|---|---|
| nach Start (Startbildschirm, ohne SoundFont) | 63 / 63 / 63 | ✅ | 63 / 63 / 63 | ✅ | < 100 MB |
| Bohemian + GeneralUser (32 MB Datei) | 103 / 103 / 103 | ✅ | 102 / 103 / 103 | ✅ | < 200 MB |
| Bohemian + Salamander (1208 MB Datei) | 1331 / 1331 / 1331 | ✅ | 1331 / 1331 / 1331 | ✅ | < Datei + 300 MB |
| Spitze bis vor dem Wechsel (vmmap peak) | 180 / 180 / 180 |  | 180 / 180 / 180 |  |  |
| Spitze beim Wechsel GeneralUser → Salamander (vmmap peak) · über dem Stand danach | 1434 / 1434 / 1434 · 102 | ✅ | 1434 / 1434 / 1434 · 102 | ✅ | < 150 MB über dem Stand danach |
| RSS-Maximum während des Wechsels (ps, alle 50 ms) | 912 / 901 / 1023 |  | 1151 / 1247 / 1265 |  |  |

**Zeiten (ms)**

| Messung | Vorher (bump2-vorher-080b627) | | Nachher (bump2-nachher-af49a22) | | Budget |
|---|---|---|---|---|---|
| Start bis erstes Bild, Startbildschirm (in der App ab `main` · ab Prozessstart) | 219 / 101 / 693 · 228 / 112 / 703 | ❌ | 227 / 112 / 696 · 240 / 123 / 709 | ❌ | < 500 ms |
| Start bis erstes Bild, mit `--song` Bohemian (ab `main` · ab Prozessstart) | 297 / 106 / 680 · 304 / 113 / 689 | ❌ | 325 / 162 / 689 · 334 / 173 / 698 | ❌ | < 500 ms |
| Start bis Ton bereit (GeneralUser, ab `main`) | 368 / 152 / 810 | ✅ | 402 / 266 / 758 | ✅ | < 1 s |
| SoundFont laden GeneralUser: lesen · Synth + Stream | 9,4 / 6,2 / 15,7 · 98,7 / 58,0 / 181,4 | ✅ | 9,0 / 6,3 / 14,4 · 74,3 / 70,1 / 95,1 | ✅ | < 300 ms |
| SoundFont laden Salamander: lesen · Synth + Stream | 339 / 344 / 352 · 5,0 / 4,9 / 5,2 | ✅ | 288 / 279 / 329 · 4,4 / 4,4 / 4,6 | ✅ | < 3 s |

**Song öffnen: Bohemian (5925 Noten), ms**

| Messung | Vorher (bump2-vorher-080b627) | | Nachher (bump2-nachher-af49a22) | | Budget |
|---|---|---|---|---|---|
| Datei lesen | 0,210 / 0,203 / 0,410 |  | 0,260 / 0,232 / 0,422 |  |  |
| MIDI parsen (midly) | 0,331 / 0,317 / 0,492 |  | 0,353 / 0,445 / 0,598 |  |  |
| Song bauen (Paarung, Tempo, Stimmen, Raster, Tonart) | 2,303 / 2,378 / 3,425 |  | 1,825 / 1,528 / 2,938 |  |  |
| Hände trennen | 2,099 / 1,888 / 3,809 |  | 1,737 / 1,684 / 2,279 |  |  |
| Hash (SHA-256) | 0,032 / 0,031 / 0,038 |  | 0,035 / 0,036 / 0,052 |  |  |
| Akkorde | 0,579 / 0,569 / 0,735 |  | 0,575 / 0,556 / 0,901 |  |  |
| View-Daten (Timeline, Roll-Noten, Live-Ziele) | 0,343 / 0,341 / 0,413 |  | 0,314 / 0,300 / 0,404 |  |  |
| alte Uhr/Stream ablösen + Laden starten | 0,059 / 0,060 / 0,092 |  | 0,057 / 0,052 / 0,077 |  |  |
| Bibliothek (alter Song, Eintrag) | 0,008 / 0,007 / 0,014 |  | 0,009 / 0,008 / 0,016 |  |  |
| Zuletzt geöffnet + Menü | 0,072 / 0,070 / 0,094 |  | 0,081 / 0,077 / 0,109 |  |  |
| Summe im UI-Thread | 6,084 / 6,218 / 9,313 | ✅ | 5,294 / 5,055 / 6,922 | ✅ | < 100 ms |
| nächstes Bild (update + encode) | 17,966 / 17,932 / 24,919 |  | 16,194 / 16,239 / 19,156 |  |  |
| bis spielbereit (neuer Stream, Ton) | 45,052 / 32,437 / 66,905 | ✅ | 50,238 / 60,662 / 66,038 | ✅ | < 200 ms |

### Einschätzung
- **Frame-Pacing unverändert gut:** p50 16,67 ms bei beiden revs, p95/p99 ~18,0/18,5 ms. Die neue rev hat 0,01 % ausgelassene Bilder (je SoundFont ein einziger Abstand über 25 ms in ~10 800) und ein max von 29,6 ms statt 24 ms; die alte keinen. Das ist ein Einzelereignis, kein Muster. 60 Bilder/s in jedem Lauf.
- **Die 120-Hz-Änderung (`9faa6622d`, AppKit-Update-Zyklus auf 120-Hz-Displays aus) ist damit nur indirekt gemessen:** Die Wiedergabe läuft bei uns mit dem Deckel `ambient_fps(60)`. Volle Rate gibt es nur bei Eingaben (Ziehen auf der Leiste, Hover), und die misst `perf.sh` nicht. Ein Lauf ohne Deckel wie `t3-120hz` bräuchte zwei Sonder-Builds; bei Bedarf nachholen.
- **Frames:** Mittel GeneralUser 2,52 → 2,23 ms, p95 gleich (3,6–3,7 ms), max 7,2 → 6,4 ms. Ausschnittswechsel p50 4,5 → 3,7 ms. Salamander p95 3,70 → 3,92 ms, noch im Budget (< 4 ms), aber knapp.
- **CPU beim Abspielen:** GeneralUser 24,5 → 23,3 %, Salamander 25,6 → 26,9 % (p95 28,2 %, Budget < 30 %). Gemischt, im Rahmen der Streuung des letzten Bumps (±1–3 Punkte). Ruhe-CPU 0,18 → 0,26 %, weit unter 1 %.
- **Audio-Callback:** gleich (p99 5–7 % des Puffers, 0 Überläufe in ~16 000 Puffern je SoundFont). Die 9 cpal-Meldungen fallen wie bisher in Start und Stream-Wechsel.
- **Langsame Starts unverändert:** p95 ~700 ms (Budget 500 ms) bei beiden revs, gleiche Zweiteilung ~110 ms / ~700 ms.
- Speicher, SoundFont laden, Song öffnen: gleich bzw. leicht besser (Summe im UI-Thread 6,1 → 5,3 ms). RSS-Maximum beim SoundFont-Wechsel 912 → 1 151 MB (ps alle 50 ms), die vmmap-Spitze ist gleich (1 434 MB): Abtastung, kein Mehrbedarf.

## Langsame Starts: Ursache gefunden (2026-12-27)

Die Zweiteilung „~110 ms oder ~700 ms bis zum ersten Bild“ liegt **nicht an Rune**, sondern an unserem `setup`: Der Start des MIDI-Keyboard-Watchers (`State::start_watcher`, legt den CoreMIDI-Client an) blockiert den Main-Thread manchmal lange.

- **Reines Rune-Programm** (leeres Fenster wie `examples/hello`, gleiche rev `af49a22`, Release, `tools/start-probe/`): 60 von 60 Starts schnell, erstes Bild präsentiert nach 87–155 ms, angezeigt nach 183–212 ms, auch Schlag auf Schlag.
- **myPiano** mit Runes Startmarken im Perf-Log (`launch_marks`, neu) und den Schritten von `setup` (`setup`, neu): Alle Rune-Schritte (Event-Loop, Fenster, GPU, erster `view`) sind bei langsamen und schnellen Starts gleich. Der Unterschied steckt ganz in `app.setup` → `app.setup.done`, und dort im Watcher:

| | `midi_watcher` | `audio_loading` | `menu` | erstes Bild |
|---|---|---|---|---|
| schnelle Starts (29 von 30) | 11–13 ms | 0 ms | 0 ms | 116–138 ms |
| erster Start nach einer Pause | 570 ms | 0 ms | 0 ms | 696 ms |

In einer Serie mit knapperen Abständen kamen auch +1 580 ms und mehr als 3 s vor: Stufen von etwa einer Sekunde, typisch für das Anlaufen des CoreMIDI-Dienstes (`MIDIServer`) nach einer Pause oder kurz nach dem Ende des letzten Clients. Darum war in `perf.sh` immer derselbe Lauf langsam (Startbildschirm Nr. 3, Song Nr. 1).

**Folge:** Kein Rune-Issue. Der Watcher muss im Main-Thread starten (CoreMIDI meldet Geräte über dessen Run-Loop), aber nicht vor dem ersten Bild: umgesetzt, siehe *MIDI-Watcher nach dem ersten Bild*. Der SoundFont-Start kostet in `setup` nichts (Laden im Hintergrund), `on_ready` dafür bringt nichts.

## MIDI-Watcher nach dem ersten Bild (2026-12-27)

Der Watcher startet jetzt in `App::on_ready` (läuft auf macOS im Main-Thread direkt nach dem ersten Bild, `rune-host/src/window/host/stepping.rs` `ready_owed`; unter Windows in den Turns danach) über `AppHandle::update`, nicht mehr in `setup`. Perf-Ereignis `midi_watcher` (ms) statt des Felds in `setup`.

`scripts/perf.sh midi-onready-af49a22` (Commit `866a48b` + Änderung, Rune `af49a22`, Standardparameter) gegen `bump2-nachher-af49a22`:

| Messung | vorher | nachher | Budget |
|---|---|---|---|
| Start bis erstes Bild, Startbildschirm (ab `main`, Mittel / p50 / p95) | 227 / 112 / 696 ❌ | 89 / 85 / 105 ✅ | < 500 ms |
| Start bis erstes Bild, mit `--song` Bohemian | 325 / 162 / 689 ❌ | 92 / 94 / 97 ✅ | < 500 ms |
| Einzelläufe Startbildschirm | 112, 123, 696, 94, 109 | 82, 83, 85, 105, 89 | |
| Einzelläufe mit Song | 689, 123, 162 | 97, 94, 83 | |
| Start bis Ton bereit (GeneralUser) | 402 / 266 / 758 | 341 / 154 / 734 | < 1 s |

- **Kein Lauf mehr über 500 ms bis zum ersten Bild**, p95 jetzt ~100 ms. Alle übrigen Budgets eingehalten (Frames p95 3,1/3,3 ms, Callback p99 5–6 %, Pacing p50 16,66 ms).
- **„Bis Ton bereit“ bleibt im ersten Lauf ~730 ms:** Der CoreMIDI-Client blockiert den Main-Thread weiter (gemessen 570–580 ms nach einer Pause), jetzt aber nach dem ersten Bild; das Abholen der geladenen SoundFont wartet so lange. Im Budget (< 1 s). Ein eigener Thread mit Run-Loop für CoreMIDI wäre der nächste Hebel (Backlog).
- **Ruhe-CPU** Mittel 0,42 %, p95 1,00 % (Budget < 1 %, Grenzwert), p50 0,13 %; vorher 0,26 % Mittel. Ein Lauf mit 25 gezeichneten Bildern in der Ruhephase. Beim nächsten Lauf beobachten.
- **Hot-Plug geprüft** mit einem virtuellen CoreMIDI-Keyboard (Swift, `MIDISourceCreate`), App nur über den Inspect-Socket gesteuert: angesteckt → Chip nennt das Gerät, Taste → verbunden, Warte-Modus schaltet, abgesteckt → „Kein MIDI-Keyboard“, erneut angesteckt → erkannt; ein beim Start schon angestecktes Gerät wird erkannt. Gleiches Verhalten wie die alte Binary (auch der kurze Übergang „MIDI-Gerät“ beim Abstecken).


## Dynamik und Pedal in der Roll (2026-12-29)

Anzeige aus [[dynamics]] Teil 3: Dynamik-Stufen in OKLCH, Pedal-Spur, Zeichen „Ped.“ (Live-Wert). Vorher: Release-Binary von `c3a8a1f` (Phase 2, ohne Anzeige; die Tabelle von `perf.py` nennt als Commit den Stand des Repos beim Messen, `26426d5`). Nachher: `bfb820c`. Beide mit `MYPIANO_PERF_BIN`, Rune `af49a22`, Standardparameter, direkt nacheinander. Bohemian Rhapsody hat kein Pedal und Dynamik nur in „Streicher 1“: Die Messung zeigt also die Grundkosten (Analyse beim Öffnen, Elemente und Live-Wert), nicht eine Datei voller Pedal-Segmente.

`scripts/perf.sh --table dyn-vorher-c3a8a1f dyn-nachher-bfb820c` (Auszug):

| Messung | vorher | nachher | Budget |
|---|---|---|---|
| Song öffnen Bohemian: View-Daten (Timeline, Roll-Noten, Live-Ziele) | 0,35 / 0,34 / 0,40 ms | 1,71 / 1,71 / 2,13 ms | |
| Song öffnen Bohemian: Summe im UI-Thread | 6,2 / 6,1 / 8,7 ms ✅ | 6,9 / 7,0 / 8,5 ms ✅ | < 100 ms |
| Frames GeneralUser Mittel / p50 / p95 | 2,19 / 2,12 / 3,00 ms ✅ | 2,22 / 2,19 / 3,16 ms ✅ | < 4 ms |
| Frames Salamander Mittel / p50 / p95 | 2,42 / 2,38 / 3,29 ms ✅ | 2,32 / 2,36 / 3,34 ms ✅ | < 4 ms |
| Frames Salamander p99 / max | 3,71 / 5,68 ms ✅ | 3,66 / 10,17 ms ✅ | < 8,3 ms (p99) |
| Pacing Salamander max · Abstände > 25 ms | 24,2 ms · 0,00 % | 159,4 ms · 0,05 % | |
| Headless `playing --at 30` p95 · Layout-Knoten | 0,361 ms · 1 135 | 0,329 ms · 1 136 | < 4 ms |
| Display-Clock-Thread, Wiedergabe GeneralUser | 0,148 % · 96 Ticks/s ✅ | 0,152 % · 98 Ticks/s ✅ | < 1 % |
| CPU Wiedergabe GeneralUser / Salamander | 15,2 / 23,8 % ✅ | 15,2 / 19,7 % ✅ | < 30 % |
| Ruhe (pausiert) Mittel / p50 / p95 · gezeichnete Bilder | 0,37 / 0,17 / 0,77 % ✅ · 20 | 0,53 / 0,33 / 1,13 % ❌ · 30 | < 1 % |
| Start bis erstes Bild mit `--song` Bohemian | 101 / 102 / 104 ms ✅ | 116 / 113 / 127 ms ✅ | < 500 ms |
| Audio-Callback p99 GeneralUser / Salamander | 5 % / 6 % des Puffers ✅ | 5 % / 7 % ✅ | < 50 % |

- **Kosten beim Öffnen:** `Dynamics::analyze` und `sustain_spans` heben die View-Daten um ~1,4 ms (5925 Noten), die Summe bleibt bei ~7 ms. Sie laufen auch beim Umschalten von Stimmen und Schaltern (`rebuild_view_data`), nie pro Frame.
- **Wiedergabe unverändert:** Frames, Display-Clock (Live-Wert „Ped.“ kommt dazu: +0,004 %), CPU und Audio im Rauschen. Ein Ausreißer im Salamander-Lauf (ein Bild 159 ms, ein Frame 10 ms, ein verspäteter Callback) nur in einem von drei Läufen; im GeneralUser-Lauf nichts dergleichen.
- **Ruhe-CPU p95 1,13 % ❌: nachgeprüft, kein App-Problem.** Die Bilder in der Ruhe (vorher 59/0/0, nachher 0/89/1 je Lauf) kommen von außen, nicht aus der App:
  - **Probe ohne Messwerkzeug drumherum** (Start wie `perf.py`, 30 s Ruhe, je 3 Läufe): alte und neue Binary 0 Bilder (einmal 2 einzelne Bilder ohne View-Neubau). Mit einem vorübergehenden Perf-Ereignis in `poll` (4 Läufe): `poll` meldet in der Ruhe keine Änderung, 0 Bilder.
  - **Ursachen der Schübe:** Fokus- und Verdeckungswechsel (das aus dem Hintergrund gestartete Messfenster war oft nicht vorn, der Editor kam dazwischen nach vorn; Rune zeichnet dann neu, einmal mit 9 View-Neubauten in 1 s) und Hover über einem Element mit Tooltip (ein Bild, wenn der Tooltip erscheint, danach still; geprüft über den Inspect-Zeiger auf Loop, Aa, Roll und Tonart).
  - **`vmmap` direkt vor der Ruhephase** hält den Prozess ~0,7 s an (daher der cpal-„underrun“ ~4,7 s nach dem Start in jedem Lauf); die Aufholarbeit zählte zur Ruhe.
  - **Behoben in `perf.py`:** Nach `vmmap` 2 s warten; das Messfenster vor der Ruhephase und vor jedem Abspielen nach vorn holen (System Events, kein Eingabe-Ereignis); pro Lauf melden, ob es vorn war und wie viele Bilder in der Ruhe gezeichnet wurden (Tabelle: „gezeichnete Bilder je Lauf (Erwartung 0) · Fenster vorn“), dazu Bildabstände > 50 ms beim Abspielen mit Zeitpunkt.
  - **Nachmessung** (`ruhe-pre-dyn-c3a8a1f` → `ruhe-dyn-bfb820c`, je 3 Läufe, 30 s Ruhe, Rest verkürzt): neue Binary 0 / 0 / 0 Bilder, Fenster vorn ja / ja / ja, Ruhe-CPU 0,17 / 0,17 / 0,17 % ✅. Alte Binary 2 / 0 / 0 Bilder, Fenster vorn nein / nein / nein (kam trotz Aufforderung nicht nach vorn), 0,29 / 0,27 / 0,40 % ✅.

### Beobachtung: Ruckler 159 ms mit Salamander (offen)

- Im dritten Hauptlauf von `dyn-nachher-bfb820c` ein Bildabstand von 159 ms beim Abspielen mit Salamander (170,2 s App-Zeit), dazu ein Frame mit 10 ms und ein verspäteter Callback. In den anderen fünf Wiedergaben (beide SoundFonts, alte und neue Binary) nicht.
- Derselbe Lauf war gestört: Mit GeneralUser 90 s lang kein einziges Bild, mit Salamander nur 1668 statt ~3600 Bilder und 11 % CPU statt ~23 %. Das Fenster war also großteils verdeckt; der Ruckler liegt kurz nach dem Wiedereinsetzen des Zeichnens. Vermutlich ein Verdeckungswechsel, nicht belegt.
- **Bei den nächsten Messungen gezielt darauf achten:** `perf.py` meldet jetzt Abstände > 50 ms mit Zeitpunkt und ob das Fenster vorn war (Zeilen „Fenster vorn je Lauf“). Tritt ein solcher Abstand mit Fenster vorn auf, ist es echt: dann Umfeld im Perf-Log (`target/perf/LABEL/lib-bN/perf-b.jsonl`) ansehen (View-Neubau `vb`, Ausschnittswechsel `rw`, Callback, Speicher).

## Weicher Clipper am Ausgang (2026-12-29)

[[0028-limiter-und-lautstaerke-ausgleich]] Teil a, gemessen offline (`cargo test --release -- --ignored --nocapture loudness_`, `src/adapters/tests_loudness.rs`), echte Engine mit zwei rustysynth-Synths, Timbres of Heaven 3.4, *Geronimo's Cadillac*, 48 kHz, 512 Frames je Puffer (Budget 10 667 µs). `scripts/perf.sh` nicht nötig: Der Clipper rechnet nur im Audio-Callback, die UI bleibt unberührt.

| Messung | ohne | mit |
|---|---|---|
| Clipper allein auf echten, übersteuerten Puffern | – | 0,47 µs je Puffer (0,004 %) |
| ganze Engine je Puffer (bester von 3 Läufen) | 83,9 µs | 84,2 µs |

- Unter −2 dBFS kostet ein Sample einen Betrag und einen Vergleich, `tanh` nur darüber (bei TOH 0,3–0,6 % der Samples). Kein Budget betroffen.
- Spitzen mit TOH ohne → mit Clipper: *You Can Win* +6,9 → 0,0 dBFS, *Geronimo's Cadillac* +6,2 → 0,0, *With a Little Love* +5,2 → 0,0, *Geronimo* +17,6 → 0,0, *Bohemian Rhapsody* (Klavier solo) −11,8 → −11,8 (unberührt).
