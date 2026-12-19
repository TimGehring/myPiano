# 0018 – Vorzähler als Bereich auf der Zeitachse, Tempo steigern als Zustandsmaschine

**Datum:** 2026-12-19 · **Status:** angenommen (Schritt 15)

## Kontext
Schritt 15 bringt zwei Übe-Hilfen ([[architecture]], *Übe-Hilfen*): einen Vorzähler (1 oder 2 Takte Klick vor der Startstelle bzw. vor Loop-A, optional vor jedem Durchlauf) und „Tempo steigern“ (pro Loop-Durchlauf schneller bis zu einem Ziel, optional nur fehlerfrei). Der Ton ist die Master-Clock, der Loop ist sample-genau im Audio-Thread, und die Roll soll im Vorlauf normal laufen. Nach [[0015-ports-und-adapters]] gehört die Logik in den Kern.

## Entscheidung
- **Der Vorzähler ist ein Bereich der Song-Zeitachse direkt vor der Startstelle** (`CountIn { start, end, … }`), keine eigene Phase neben der Uhr. Die Position läuft durch ihn hindurch wie sonst auch; der Sequencer schaltet darin nur die NoteOns der Song-Noten stumm und gibt Klicks aus. So bleiben Uhren, Anker, Extrapolation, Loop-Faltung und Anzeige unverändert gültig, das Tempo-Prozent wirkt von selbst, und am Songanfang heißt das schlicht: negative Positionen.
- **Takt und Tempo von der Startstelle**, nicht von den Takten davor: Man hört das Tempo, das danach gespielt wird. Gleichmäßige Schläge mit der Länge des Schlags an der Startstelle, auf dem rückwärts verlängerten Raster (der Puls läuft ohne Versatz in die Musik weiter). 6/8 zählt wie das Schlagraster in punktierten Vierteln.
- **Vor jedem Durchlauf = der Loop trägt den Vorzähler** (`LoopSpan::count_in`): Der Umbruch an B springt auf A − Vorlauf und macht den Bereich scharf. „Scharf“ wird ein Bereich nur durch `play_counted` oder einen Umbruch; wer ohne Umbruch hineinläuft, hört die Musik. Der Sequencer hat höchstens einen scharfen Bereich.
- **Klicks auf Kanal 10 über die aktuelle Klangquelle** (GM 76/77, Eins lauter): Kein eigener Synth, kein eigener Weg für den MIDI-Ausgang; Zeitstempel und Latenz-Ausgleich gelten wie für jede Note.
- **Pause im Vorlauf → an dessen Ende**, ein neues Play zählt erneut vor. Es bleibt nie eine negative Position stehen (Bibliothek, Sprünge, Taste A).
- **Tempo steigern ist eine reine Zustandsmaschine** (`aids::TempoRamp`), die App treibt sie: Durchläufe kommen als monotoner Zähler aus der Uhr (`Clock::loop_passes`, im Transport beim Umbruch gezählt), falsche Noten aus `judge` als Zähler des `InputSide`. Die App setzt das neue Tempo wie über den Regler (`set_speed`). Ein von Hand bewegter Regler wird zum neuen Stand.

## Alternativen
- **Vorzähler als eigene Phase im Transport** (Position steht, ein Klick-Takt läuft vorweg): Die Roll stünde im Vorlauf still oder bräuchte eine zweite Zeitachse; Anker, Extrapolation und Loop-Faltung bekämen einen Sonderfall.
- **Klicks als Noten einer zusätzlichen Stimme im Song:** einfach für „einmal“, aber für jeden Loop-Durchlauf müssten Noten vor A dauernd neu gebaut werden (Allokation, Sequencer neu), und die Klicks erschienen in Stimmenliste und Roll.
- **Tempo aus den Takten vor der Startstelle:** wörtlich „vor“, aber bei einem Tempowechsel an A klickte es im falschen Tempo.
- **Tempo im Audio-Thread steigern:** sample-genau, aber die Regel (Bedingung, Ziel, Anzeige) läge im Callback; die UI ist ohnehin binnen eines Frames dran, und das neue Tempo greift ab dem Umbruch.
- **Durchläufe in der App aus der Position erkennen** (Rücksprung): verwechselt Sprünge mit Umbrüchen.

## Folgen
- `Clock` hat zwei neue Methoden (`play_counted`, `loop_passes`), `LoopSpan` ein neues Feld, `Command` eine neue Variante, `Published` ein neues Feld.
- Im scharfen Vorlauf vor A fallen die Noten des Takts davor stumm durch die Roll und leuchten auf der Klaviatur („Roll läuft normal“). Feedback zählt dort nicht für den Warte-Modus.
- Mit „Tempo steigern“ baut jeder Durchlauf die View einmal neu (Regler und Anzeige), sonst bleibt es bei 0 Rebuilds während der Wiedergabe.

## Getestet
2026-12-19 in der installierten App: Klick des Vorzählers mit SoundFont und am MIDI-Ausgang (MB PRO.DX) gehört, Tempo steigern im Loop funktioniert.
