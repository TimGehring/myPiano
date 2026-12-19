# 0017 – Eigene Tooltips und eine Tabelle für Tastenkürzel

**Datum:** 2026-12-19 · **Status:** angenommen (Schritt 14)

## Kontext
UX-Pass 2 ([[ux-pass-2]]) verlangt: Jedes ausgegraute Bedienelement sagt, warum es aus ist und was zu tun ist, in einem einheitlichen Hinweis-Stil (fette erste Zeile, Fläche `#23262d`, max. 360 pt). Dazu eine Übersicht aller Tastenkürzel, die nicht von der echten Belegung abweichen darf.

## Entscheidung
- **Tooltips zeichnet myPiano selbst** (`ui::hint`). Runes `.help()` ist auf macOS ein nativer AppKit-Tooltip: nicht gestaltbar (kein fetter Titel, keine Farben, eigene Systemverzögerung). Eigene Tooltips: `on_hover_change` (wirkt auch an deaktivierten Elementen und ist kein Trefferziel), Ruhezeit 0,5 s über `poll` + `wake_after` (`Tx` kennt keine Uhrzeit), Darstellung per `portal` in eine fenstergroße Ebene an der Wurzel und `anchored` unter dem Element (kippt und bleibt im Fenster). Gekürzte Namen behalten den nativen Volltext-Tooltip (`help_when_truncated`), der ist dort richtig.
- **Native Menüs** kennen keine Tooltips: Der Grund steht im Eintrag selbst („… (schon 0 ms)“), Infotexte als ausgegraute Zeile unter der Überschrift.
- **Eine Tabelle für Tastenkürzel:** `app::shortcuts::SHORTCUTS`. Tastenbehandlung (`on_key_capture`/`on_key`), Übersicht („?“) und das Menü-Kürzel ⌘O lesen sie. Ein Test drückt jede Taste und vergleicht die belegten mit der Übersicht.

## Alternativen
- **`.help()` überall:** kein Aufwand, aber verletzt den Hinweis-Stil und erscheint mit Systemverzögerung (~1 s).
- **Übersicht von Hand pflegen:** läuft beim nächsten neuen Kürzel auseinander.

## Folgen
- Jedes neue Bedienelement, das aus sein kann, bekommt `hinted(…)`; der Audit-Test (`every_grayed_out_control_explains_itself`) schlägt sonst fehl, wenn es in einer der geprüften Lagen ausgegraut ist.
- Neue Tasten nur über `SHORTCUTS`.
