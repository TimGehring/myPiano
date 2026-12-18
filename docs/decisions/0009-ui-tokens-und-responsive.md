# 0009 – Design-Tokens zentral, Seitenleiste nach Fensterbreite, Klaviatur-Zoom

**Datum:** 2026-12-18 · **Status:** angenommen

## Kontext
Schritt 7 setzt das abgestimmte Redesign um ([[ui-redesign]]). Bis dahin standen Farben und Maße als Hex-Werte und Konstanten verstreut in `ui.rs`, die Seitenleiste hatte eine feste Breite, und die Klaviatur verteilte die Fensterbreite einfach auf alle Tasten des Bereichs (bei 7 Oktaven unter 18 pt pro weißer Taste). Drei Fragen waren offen:
- Wo leben Tokens, damit `ui.rs` nur noch Aufbau ist?
- Wie verträgt sich „unter ~1100 pt automatisch eingeklappt“ mit einem Button, den man auch von Hand drückt?
- Wie zoomt die Klaviatur, ohne Timeline, Glow-Arrays und Display-Clock vom Fenster abhängig zu machen?

## Entscheidung
- **`src/style.rs`** enthält alle Tokens der Spezifikation (Farben als `0xRRGGBB`, weil `Color::srgb` kein `const fn` ist), Radien, Schriftstile (`TextStyle` als `const`, Zahlen mit `'tnum' 1`), Maße und die kleinen reinen Regeln dazu: `voice_rgb`/`is_striped` (16er-Palette, ab Stimme 17 gestreift), `bar_rgb` (schwarze Tasten ~35 % dunkler, pro Farbe in `BLACK_KEY_PALETTE`, damit der Notenname ≥ 4,5 : 1 erreicht), `note_name_fits` (≥ 22 × 24 pt), `note_label_rgb`, `is_narrow`. Die Icons stehen als SVG in `src/icons.rs`. `ui.rs` hat keine Hex-Werte mehr.
- **Seitenleiste:** `State::sidebar_choice: Cell<Option<SidebarChoice { open, narrow }>>`. Ohne Wahl ist sie ab 1100 pt offen, darunter zu. Eine Wahl per Button gilt nur, solange das Fenster auf derselben Seite der Schwelle bleibt. Überquert es die Schwelle, vergisst die View die Wahl (`State::sidebar_open_at`, daher `Cell`). Zieht man das Fenster also schmal, klappt die Leiste immer zu, und breit geht sie wieder auf.
- **Klaviatur-Zoom nur in der View:** `KeyLayout::fit_zoomed(range, note_span, width, 18, 56)`. Passt der Bereich der Timeline (auf Oktaven gerundet) bei 18 pt nicht, zeigt die Klaviatur die sichtbaren Noten (tiefste bis höchste) plus so viel Umgebung, wie bei 18 pt noch passt, abwechselnd unten und oben. Der gezoomte Bereich ist immer ein Teil von `Timeline::range`. Glow-Arrays, `LiveTargets` und Display-Clock bleiben deshalb unverändert, die View indiziert sie weiter über `timeline.range`. Passen schon die Noten allein nicht, werden die Tasten schmaler als 18 pt, damit keine Note verschwindet.
- **Bedienleiste = Titelleiste** (Nachtrag): `App::titlebar(Titlebar::new(52))` statt der Standard-Titelleiste über dem Inhalt. Die native Ampel bleibt, Rune zentriert sie in der Leiste und misst ihre Breite (`chrome_insets().leading`), die View lässt diesen Platz frei. Ziehen und Doppelklick über `.window_drag()`.

## Alternativen
- **Tokens als Rune-Theme** (`tok::theme` überschreiben): Runes Theme kennt unsere Begriffe (Stimmenpalette, Tastenfarben, Akzent nur für Zustände) nicht. Eigene Konstanten sind einfacher und testbar.
- **Seitenleiste als reine Funktion der Breite ohne Vergessen** (Wahl bleibt gespeichert und gilt wieder, sobald das Fenster zurückkommt): Wer schmal von Hand öffnet, über breit geht und wieder schmal wird, behält die offene Leiste. Das widerspricht „unter ~1100 pt automatisch eingeklappt“ und hat der Test gezeigt.
- **Zoom in der Timeline** (Bereich nach Fensterbreite): Jeder Resize hätte Timeline, Live-Ziele und den Thread neu bauen müssen.
- **Horizontales Scrollen der Klaviatur:** mehr Bedienung und Roll und Tasten müssten synchron scrollen. Der Zoom auf die sichtbaren Noten reicht bei allen Testsongs.

## Folgen
- Neue visuelle Werte nur in `style.rs` eintragen, mit Kommentar, ob sie aus der Spezifikation kommen oder ergänzt sind.
- Die View schreibt in ein `Cell` (wie `view_builds`). Das ist die einzige Zustandsänderung aus `view()`, deterministisch und nur bei Resize über die Schwelle.
