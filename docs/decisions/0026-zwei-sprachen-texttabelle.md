# 0026 – Zwei Sprachen über eine typisierte Texttabelle

**Status:** angenommen (27.12.2026), Umsetzung in Phasen a–d ([[i18n]])

## Kontext

Die Oberfläche ist nur deutsch, Notennamen sind deutsch (H statt B). Für das öffentliche Repo und englischsprachige Nutzer braucht es Englisch. Notennamen sind eine eigene Frage: Wer deutsch gelernt hat, will vielleicht H auch in englischer UI, und umgekehrt.

## Entscheidung

- **Zwei unabhängige Einstellungen:**
  - **UI-Sprache:** Standard ist die Systemsprache, ermittelt über `rune::system_languages()` (auch auf dem iPad).
  - **Notennamen:** Standard wie die UI-Sprache.

  Beide werden in `Globals` gespeichert und lassen sich ohne Neustart umschalten (Menü „Aa“, iPad-Panel).
- **Namen im Kern:** Noten-, Akkord-, Tonart- und GM-Namen sind reine Funktionen im Kern (`theory::naming`), mit Parameter `NoteNaming` bzw. `Lang`. Übrige UI-Texte formatiert der Kern nicht mehr; er liefert Daten (Enums), die UI formatiert.
- **Schreibweise:**
  - Deutsch bleibt wie heute ([[0020-tonart-und-schreibweise]]): Noten und Akkorde mit `C# F#` und `Es As B H`; „Cis/Fis“ nur in Tonartnamen („Fis-Dur“, „cis-Moll“).
  - Englisch: `C# Eb F# Ab Bb B`.
  - Lange Namen nur für Tonarten („c-Moll“ / „C minor“). Akkorde bleiben kurz, nur der Grundton wird übersetzt („Hm“ → „Bm“).
- **Vorzeichen in beiden Systemen als ASCII** (`#`, `b`). Runes eingebaute Schriften haben kein ♯/♭; der Rückfall auf Systemschriften ist auf macOS sichtbar kleiner und auf iPad/Windows ungeprüft. ♯/♭ bleibt eine spätere Option.
- **UI-Texte:**
  - Ein Struct `Texts` (Unter-Structs pro Bereich) mit je einer Konstante `DE` und `EN`.
  - Parametrisierte Texte und Plurale sind Funktionsfelder.
  - Eine fehlende Übersetzung ist ein **Compilerfehler**.
- **Keine i18n-Bibliothek**, auch nicht Runes `rune-i18n`: Dort ist nur der Schlüssel compile-geprüft, und fehlende Übersetzungen fallen zur Laufzeit still auf die Quellsprache zurück. Für zwei Sprachen mit einfachen Pluralen bringen Kataloge, Build-Skript und ICU mehr Aufwand als Nutzen.

## Folgen

- Neue Texte nur über `Texts`, Notennamen nur über `theory::naming` (Konvention in `CLAUDE.md`, ab Phase b).
- Snapshots in beiden Sprachen (`MYPIANO_LANG=en`), ein Test gegen deutsche Reste im EN-Modus, ein Test „EN ≠ DE“ mit Allowlist.
- Achtung: „B“ heißt deutsch b, englisch h. Tabellentests über alle Tonklassen, und Notennamen werden nie zurückgeparst.
- Systemdialoge und Runes Standardmenüs folgen der Systemsprache, nicht der App-Einstellung.
- Eine dritte Sprache wäre eine weitere Konstante; der Compiler zeigt jedes fehlende Feld.
