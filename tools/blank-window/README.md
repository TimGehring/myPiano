# Leeres Fenster zählen (für Rune-Bumps)

Werkzeuge aus der Untersuchung „Fenster bleibt zufällig leer“ (siehe `docs/rune-notes.md`, Abschnitt *Leeres Fenster*). Bei jedem Rune-Bump einmal laufen lassen.

Voraussetzungen: macOS, Xcode-Command-Line-Tools (`swiftc`), Freigabe **Bildschirmaufnahme** für das Terminal bzw. VS Code (Systemeinstellungen → Datenschutz & Sicherheit). Während der Zählung öffnet sich das App-Fenster 20× kurz. Andere Fenster bleiben dabei außen vor, weil nur das App-Fenster aufgenommen wird.

## Ablauf bei einem Bump

```sh
tools/blank-window/build-helpers.sh                    # einmalig: target/tools/{winid,colors}
git apply tools/blank-window/debug-knobs.patch          # Debug-Knöpfe (NIE committen)
cargo build --release --features rune/tooling
# Nie die echte library.json (CLAUDE.md): eigener Ordner, SoundFont per Symlink
export MYPIANO_LIBRARY_DIR=$PWD/target/blank-window-lib
mkdir -p $MYPIANO_LIBRARY_DIR/soundfonts
ln -sf ~/Library/Application\ Support/myPiano/soundfonts/GeneralUser-GS.sf2 $MYPIANO_LIBRARY_DIR/soundfonts/

# minimaler Fall: Wurzel + ein großes schlichtes Rechteck, ohne setup
MYPIANO_R0=1 MYPIANO_ROLL=x MYPIANO_VIEW=r MYPIANO_NO_SETUP=1 \
  tools/blank-window/shot.sh min 20 | awk '{print $6}' | sort | uniq -c
# echte App (Test-Song, mit SoundFont)
tools/blank-window/shot.sh app 20 --song assets/midi/test.mid | awk '{print $6}' | sort | uniq -c

git apply -R tools/blank-window/debug-knobs.patch       # Patch wieder entfernen
rm -f target/shot-* target/heal-*
```

Ausgabe: Anteil der häufigsten Farbe pro Start. **~99 % = leer**, gut ist ~61 % (App) bzw. ~92 % (minimal, seit dem neu erzeugten Patch in Schritt 17: das Rechteck füllt fast das ganze Fenster, der Rand hat die Wurzelfarbe; vorher ~63 %). Wenn sich die View ändert, verschieben sich die Werte. Dann einmal ein Bild ansehen.

Wenn der Patch nach Code-Änderungen nicht mehr passt: Die Knöpfe sind klein (`setup` in `src/app/hooks.rs`, `view` in `src/ui/mod.rs`), einfach neu von Hand einbauen und den Patch aus einer Kopie der beiden Dateien neu erzeugen (`diff -u a/src/… b/src/…`, Pfade mit `a/`/`b/`, damit `git apply` ihn nimmt). Nie zusammen mit anderen Änderungen committen.

## Knöpfe im Debug-Patch

Seit Schritt 17 (Rune-Bump `98390fe`) enthält der Patch nur noch die Knöpfe der beiden gezählten Fälle; die übrigen aus der Untersuchung (`MYPIANO_AUDIO_DELAY_MS`, `MYPIANO_KICK_*`, Zeitstempel, Backtrace) stehen in der Git-Geschichte (`git log -p -- tools/blank-window/debug-knobs.patch`).

| Variable | Wirkung |
|---|---|
| `MYPIANO_NO_SETUP=1` | `setup` macht nichts: kein Display-Clock-Thread, kein SoundFont-Laden, keine Wakes |
| `MYPIANO_VIEW=r` + `MYPIANO_ROLL=x` | minimale View: Wurzel mit Padding und Füllung + ein großes schlichtes Rechteck (kein `live_offset`, kein `clip_soft`) |
| `MYPIANO_R0=1` | Rechteck ohne Eckenradius |
| `MYPIANO_RED=1` | Wurzel rot füllen (zeigt, ob die Wurzel gezeichnet wird oder nur der Fensterhintergrund) |

Nützliche Rune-Schalter: `RUNE_CPU_FIRST=0|only`, `RUNE_GPU_LOG=1`, `MTL_DEBUG_LAYER=1`.

## Weitere Skripte

- `heal.sh LABEL RUNS METHODE [PARAMS]`: Aufnahme vor und nach einer Inspect-Methode, z. B. `heal.sh rs 8 window.resize '{"window":"main","width":980,"height":700}'`.
- `APP=pfad/zum/binary shot.sh …`: anderes Programm zählen, z. B. Runes `examples/hello`.
