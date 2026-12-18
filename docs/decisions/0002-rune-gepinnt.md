# 0002 – Rune als UI-Framework, auf eine feste rev gepinnt

**Datum:** 2026-12-18 · **Status:** angenommen

## Kontext
Rune (anomalyco) ist ein natives GPU-UI-Framework in Rust, pre-release und ohne Releases. Alternativen wären GPUI (reifer) oder eine Web-UI.

## Entscheidung
Rune, weil Falling Notes von GPU-Rendering und dem Motion-System profitieren und das Projekt auch zum Lernen von Rune dient. Die Abhängigkeit zeigt auf eine feste `dev`-rev und wird nur bewusst angehoben.

## Folgen
API-Brüche bei Updates sind möglich, daher die Pin-Tabelle in [[rune-notes]]. Wissen über Rune wird aktiv dokumentiert.
