# Architektur

> Stand: Entwurf vom 18.12.2026, wird im Chat ausgearbeitet.

## Leitidee
Die UI ist eine **reine Funktion des Zustands**: `view(&State) -> El`. Song-Daten sind nach dem Import unveränderlich. Was sich ändert, ist nur der Transport (Zeit, Tempo, Play/Pause) und die Einstellungen.

## Module (geplant)
| Modul | Aufgabe |
|---|---|
| `song` | Internes Modell: `Song { tracks, tempo_map }`, `Note { midi, start_s, duration_s, velocity, track }`. Import aus MIDI (`midly`), Umrechnung von Ticks in Sekunden über die Tempo-Map. |
| `transport` | Position, Wiedergabegeschwindigkeit (z. B. 50–100 %), Play/Pause, Loop-Bereich. |
| `audio` | Eigener Thread: `rustysynth` + `cpal`. Bekommt Befehle über einen Channel und ist die **Master-Clock**. |
| `input` | MIDI-Keyboard über `midir`; „Warten auf richtige Taste“-Modus. |
| `theory` | Notennamen (deutsch), Akkorderkennung aus gleichzeitig klingenden Noten. |
| `ui` | `roll` (fallende Noten), `keyboard`, `controls`, `track_picker`. |

## Zeit & Synchronisation
- Die Audio-Ausgabe gibt den Takt vor. Die UI liest die aktuelle Position (Kandidat: `rune::Latest<T>` für Hintergrundwerte) und zeichnet jeden Frame neu.
- **Offen:** Wie Rune pro Frame animiert bzw. neu zeichnet, wenn sich ein Wert aus einem Hintergrund-Thread ändert. Siehe [[rune-notes]].

## Offene Fragen
- Datei öffnen: Rune-`file_dialog` vs. Drag-and-drop (`examples/drop-files`)
- SoundFont: welche (Lizenz!) und ob sie gebündelt wird
- Wie Spuren in Melodie/Begleitung aufgeteilt werden (MIDI-Kanal, Spurname, Tonhöhe)
