# Leeres Fenster zählen (für Rune-Bumps)

Werkzeuge aus der Untersuchung „Fenster bleibt zufällig leer“ (siehe `docs/rune-notes.md`, Abschnitt *Leeres Fenster*). Bei jedem Rune-Bump einmal laufen lassen.

Voraussetzungen: macOS, Xcode-Command-Line-Tools (`swiftc`), Freigabe **Bildschirmaufnahme** für das Terminal bzw. VS Code (Systemeinstellungen → Datenschutz & Sicherheit). Während der Zählung öffnet sich das App-Fenster 20× kurz. Andere Fenster bleiben dabei außen vor, weil nur das App-Fenster aufgenommen wird.

## Ablauf bei einem Bump

```sh
tools/blank-window/build-helpers.sh                    # einmalig: target/tools/{winid,colors}
git apply tools/blank-window/debug-knobs.patch          # Debug-Knöpfe (NIE committen)
cargo build --release --features rune/tooling

# minimaler Fall: Wurzel + ein großes schlichtes Rechteck, ohne setup
MYPIANO_R0=1 MYPIANO_ROLL=x MYPIANO_VIEW=r MYPIANO_NO_SETUP=1 \
  tools/blank-window/shot.sh min 20 | awk '{print $6}' | sort | uniq -c
# echte App
tools/blank-window/shot.sh app 20 | awk '{print $6}' | sort | uniq -c

git checkout src/main.rs src/ui.rs                      # Patch wieder entfernen
rm -f target/shot-* target/heal-*
```

Ausgabe: Anteil der häufigsten Farbe pro Start. **~99 % = leer**, gut ist ~60 % (App) bzw. ~63 % (minimal). Wenn sich die View ändert, verschieben sich die Werte. Dann einmal ein Bild ansehen.

Wenn der Patch nach Code-Änderungen nicht mehr passt: Die Knöpfe sind klein (Umgebungsvariablen in `setup`, `poll`, `load_audio` und `ui::view`), einfach neu von Hand einbauen und den Patch mit `git diff src > tools/blank-window/debug-knobs.patch` erneuern.

## Knöpfe im Debug-Patch

| Variable | Wirkung |
|---|---|
| `MYPIANO_NO_SETUP=1` | `setup` macht nichts: kein Display-Clock-Thread, kein SoundFont-Laden, keine Wakes |
| `MYPIANO_AUDIO_DELAY_MS=n` | SoundFont-Laden künstlich um n ms verzögern |
| `MYPIANO_VIEW=crk` | welche View-Teile: `c` Bedienleiste, `r` Notenrolle, `k` Klaviatur |
| `MYPIANO_ROLL=osn` / `x` | Rolle: `o` `live_offset`, `s` `clip_soft`, `n` Noten. `x` = Rolle ohne Ebene |
| `MYPIANO_R0=1` | Rolle ohne Eckenradius |
| `MYPIANO_RED=1` | Wurzel rot füllen (zeigt, ob die Wurzel gezeichnet wird oder nur der Fensterhintergrund) |
| `MYPIANO_KICK_MS=n` | nach n ms wecken, `poll` liefert einmal `true` (View-Rebuild) |
| `MYPIANO_KICK_LIVE=1` | beim Kick zusätzlich `roll_offset` ändern |

Außerdem: Zeitstempel `DBG … ms` auf stderr (`main`, `setup`, jeder `poll`, `view BxH`, `install_audio`) und ein Backtrace beim zweiten View-Build (`BT …`).

Nützliche Rune-Schalter: `RUNE_CPU_FIRST=0|only`, `RUNE_GPU_LOG=1`, `MTL_DEBUG_LAYER=1`.

## Weitere Skripte

- `heal.sh LABEL RUNS METHODE [PARAMS]`: Aufnahme vor und nach einer Inspect-Methode, z. B. `heal.sh rs 8 window.resize '{"window":"main","width":980,"height":700}'`.
- `APP=pfad/zum/binary shot.sh …`: anderes Programm zählen, z. B. Runes `examples/hello`.
