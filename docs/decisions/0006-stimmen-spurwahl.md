# 0006 – Stimmen statt Spuren, Vorschlag für die Spurwahl

**Datum:** 2026-12-18 · **Status:** angenommen

## Kontext
Schritt 4 soll wählen lassen, was man übt (Melodie, Begleitung, beides) und was man hört. MIDI-Spuren taugen dafür schlecht:
- Format-0-Dateien haben **eine** Spur mit allen Kanälen. Spurwahl wäre dort gar nicht möglich.
- Viele Dateien haben keine Spurnamen (Bohemian Rhapsody: 13 Spuren, alle ohne Namen).
- Eine Spur kann mehrere Kanäle mischen, und Schlagzeug (Kanal 10) gehört nicht auf die Klaviatur.

## Entscheidung
- **Stimme = (Spur, MIDI-Kanal).** Der Import teilt jede Spur nach Kanal. `Song::voices` ersetzt `Song::tracks`, jede Note gehört zu genau einer Stimme. Kanal 10 ist immer eine eigene Stimme (Schlagzeug).
- **Name:** Spurname, sonst deutscher GM-Instrumentname aus dem ersten Program Change, sonst „Stimme N“.
  - Ergänzung: Den Spurnamen bekommt eine Stimme nur, wenn ihre Spur **genau eine** Stimme hat. In Format 0 ist der Name der einzigen Spur meist der Songtitel und würde sonst auf allen Stimmen stehen.
  - Schlagzeug heißt „Schlagzeug“ (der Program Change wählt auf Kanal 10 ein Drum-Kit, kein Instrument).
  - Doppelte Namen bekommen eine Nummer („Klavier 2“).
- **Zwei Schalter pro Stimme:** sichtbar (Roll + Tasten-Glow) und hörbar (Gain 0/1 über `Command::SetVoiceGain`, vorher `SetTrackGain`).
- **Vorschlag beim Laden** als reine Funktion `suggest_mix`: Klavier (GM 0–7) sichtbar und hörbar, andere Stimmen hörbar und unsichtbar, Schlagzeug weder noch. Ohne Klavier wird die Stimme mit der höchsten mittleren Tonhöhe (ohne Schlagzeug) sichtbar.
  - Ohne Program Change gilt das Instrument als unbekannt, nicht als Klavier. Laut GM wäre es Programm 0, aber viele Dateien setzen einfach nichts. Raten wäre hier schlechter als die Melodie-Regel.
- **Presets:** „Nur Klavier“, „Melodie“, „Alles“ (Regeln in `docs/architecture.md`, *Stimmen & Spurwahl*). „Alles“ zeigt Schlagzeug trotzdem nicht an, spielt es aber.
- **Tastenbereich** aus den sichtbaren Stimmen. Blendet man den Bass aus, wird die Klaviatur schmaler und die Tasten breiter.
- **Song öffnen** (Dialog, Drag-and-drop): neuer Stream mit neuem Sequencer und der schon geladenen SoundFont, statt den Sequencer per Command im laufenden Stream zu tauschen.

## Alternativen
- **Spuren als Einheit** (Kanal nur für Format 0 aufteilen): zwei Regeln statt einer, und gemischte Format-1-Spuren blieben ungetrennt.
- **Ein Schalter pro Stimme** (aktiv = sichtbar + hörbar, sonst leise): Man will die Begleitung oft hören, aber nicht sehen. Zwei Schalter sind ehrlicher.
- **Leiser statt stumm** für nicht gewählte Stimmen: Lautstärke pro Stimme steht im Backlog. Der Befehl kann Gains zwischen 0 und 1 schon.
- **Sequencer im laufenden Stream tauschen** (`Command` mit neuem Sequencer, alten zurückschicken, im UI-Thread freigeben): kein Stream-Neustart, aber ein zweiter Ringpuffer zurück und eine Allokation, die nie im Callback freigegeben werden darf. Bei einem Songwechsel hält die Wiedergabe ohnehin an, ein kurzer Neustart des Streams fällt nicht auf.
- **Melodie über Spurnamen erkennen** („Melody“, „Lead“, „Vocal“): unzuverlässig und sprachabhängig. Die mittlere Tonhöhe braucht keine Namen.

## Folgen
- Format-0-Dateien lassen sich genauso wählen wie Format 1.
- `Note::track` heißt jetzt `Note::voice`. Die Roll-Farbe hängt an der Stimme (`TRACK_COLORS[voice % 8]`), die Glow-Farbe auch.
- Eine Stimme, die nur aus wenigen hohen Noten besteht (Effekte, Glocken), kann die Melodie-Regel gewinnen. Gegenmittel, falls das in echten Songs stört: Mindestanteil an Noten. Noch nicht eingebaut.
- Die Notenpaarung ([[0004-noten-paarung]], Nachtrag) kürzt Überlappungen nur noch innerhalb eines Kanals. Sonst kürzte die Bassdrum (Taste 36) in einer Format-0-Datei den Bass auf C2, auch hörbar.
- Backlog: Hände trennen (eine Klavierstimme in links/rechts), Auswahl pro Song speichern, Lautstärke pro Stimme.
