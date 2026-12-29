//! Hauptbereich: Notenrolle, Streifen, Sync-Anzeige, Hinweise.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use rune::VirtualItems;

use super::*;
use crate::app::RollWindow;
use crate::display::Scrub;
use crate::playback::Clock;
use crate::song::pedal::PedalSpan;
use crate::theory::chords::ChordMark;

// ─────────── Hauptbereich ───────────

pub(super) fn stage(s: &State, m: &Metrics) -> El {
    let stage = col().key("stage").grow(1.0).min_w(0.0);
    let stage = if m.touch {
        let [top, side, bottom] = m.main_pad;
        stage.pt(top).px(side).pb(bottom).gap(st::TOUCH_MAIN_GAP)
    } else {
        stage.padding(st::MAIN_PADDING).gap(st::MAIN_GAP)
    };
    stage
        .items_center()
        .child(if s.start_screen {
            start_screen(s, m)
        } else {
            note_roll(s, m)
        })
        .child(chord_bar(s, m))
        .child(keyboard(s, m))
}

/// Diagonale Streifen `/` als Polygone in einem `width × height`-Rechteck: Bänder
/// `c ≤ x + y ≤ c + STRIPE_WIDTH` mit `c` im Abstand `STRIPE_PERIOD`, auf das Rechteck
/// zugeschnitten (Sutherland–Hodgman gegen zwei Halbebenen).
pub fn stripe_bands(width: f32, height: f32) -> Vec<Vec<[f32; 2]>> {
    let rect = vec![[0.0, 0.0], [width, 0.0], [width, height], [0.0, height]];
    let mut bands = Vec::new();
    let mut c = -st::STRIPE_WIDTH;
    while c < width + height {
        let lower = clip_half_plane(&rect, |p| p[0] + p[1] - c);
        let band = clip_half_plane(&lower, |p| c + st::STRIPE_WIDTH - p[0] - p[1]);
        if band.len() >= 3 {
            bands.push(band);
        }
        c += st::STRIPE_PERIOD;
    }
    bands
}

/// Teil des konvexen Polygons mit `side(p) ≥ 0` (`side` ist affin).
pub(super) fn clip_half_plane(poly: &[[f32; 2]], side: impl Fn([f32; 2]) -> f32) -> Vec<[f32; 2]> {
    let mut out = Vec::with_capacity(poly.len() + 2);
    for (i, &a) in poly.iter().enumerate() {
        let b = poly[(i + 1) % poly.len()];
        let (sa, sb) = (side(a), side(b));
        if sa >= 0.0 {
            out.push(a);
        }
        if (sa >= 0.0) != (sb >= 0.0) {
            let t = sa / (sa - sb);
            out.push([a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]);
        }
    }
    out
}

/// Streifen-Ebene für einen Balken (oder Farbpunkt) ab Stimme 17.
pub(super) fn stripes(width: f32, height: f32) -> El {
    let color = rgba(st::BLACK, st::STRIPE_ALPHA);
    let shape = stripe_bands(width, height)
        .into_iter()
        .fold(Shape::new(), |shape, band| shape.fill(band, color));
    canvas(shape).size(width, height)
}

/// Viewport (geclippt) mit einer Ebene, die alle Noten in Song-Koordinaten enthält:
/// Unterkante der Ebene = Song-Anfang, eine Note bei `start` liegt `start × px_pro_s` darüber.
/// `live_offset = [0, pos × px_pro_s]` schiebt die Ebene nach unten, sodass Noten bei `pos`
/// die Unterkante des Viewports (die Klaviatur) erreichen. Darunter feste Führungslinien an
/// jeder weißen Taste (an C kräftiger).
pub(super) fn note_roll(s: &State, m: &Metrics) -> El {
    let keys = &m.keys;
    let roll_h = m.roll_h;
    let pps = s.timeline.px_per_s;
    let mut roll = el()
        .key("roll")
        .size(keys.width(), roll_h)
        .fill(rgb(st::SURFACE))
        .radius(st::RADIUS_CONTROL)
        .clip_soft(0.0);
    for midi in keys.range.iter().filter(|&m| !is_black(m)).skip(1) {
        let alpha = if midi % 12 == 0 {
            st::GUIDE_C_ALPHA
        } else {
            st::GUIDE_ALPHA
        };
        roll = roll.child(
            el().size(1.0, roll_h)
                .absolute(keys.key_x(midi), 0.0)
                .fill(rgba(st::WHITE, alpha)),
        );
    }
    let layer_h = (s.timeline.duration_s as f32 * pps).max(roll_h);
    let geometry = RollGeometry {
        keys: *keys,
        pps,
        roll_h,
        inset: (keys.black_w * 0.08).clamp(1.0, 3.0),
    };
    // Akkord-Markierungen: Linien unter den Balken, Etiketten darüber (siehe `chord_marks`).
    let marks = if s.show_chord_marks {
        s.chords.marks(f64::from(st::CHORD_MARK_GAP / pps))
    } else {
        Vec::new()
    };
    // Nur der Ausschnitt um die Position ist gemountet (siehe `RollItems`): Rune läuft jeden
    // Frame über alle Knoten, auch die unsichtbaren.
    let items = RollItems {
        clock: s.clock.clone(),
        scrub: s.scrub.clone(),
        visible_s: f64::from(roll_h / pps),
        loop_start: s.active_loop_start(),
        window: Cell::new(RollWindow::default()),
        notes: s.notes.clone(),
        marks,
        keys: *keys,
        layer_h,
        pps,
        inset: geometry.inset,
        show_note_names: s.show_note_names,
        pedal: if s.show_pedal {
            s.pedal.clone()
        } else {
            Arc::default()
        },
        pedal_mark: s.texts().toolbar.pedal_mark,
    };
    // Klick auf eine Note bei Pause: Sie wechselt die Hand (Schritt 18). Treffer aus der
    // Geometrie (`note_at`), die Items der Ebene bleiben ohne Handler.
    if s.song.hands.is_some_and(|h| h.adjustable()) {
        roll = roll.on_drag(move |s: &mut State, d: &mut Drag, tx: &mut Tx| {
            let click = d.phase == rune::Phase::Up
                && !d.cancelled()
                && (d.x - d.start_x).abs() < CLICK_SLOP
                && (d.y - d.start_y).abs() < CLICK_SLOP;
            let hit = click
                && !s.clock.is_playing()
                && note_at(&s.notes, &geometry, s.clock.position(), d.x, d.y)
                    .is_some_and(|i| s.toggle_note_hand(i));
            if !hit {
                tx.live_only();
            }
        });
    }
    let layer = el()
        .key("roll-layer")
        .size(keys.width(), layer_h)
        .absolute(0.0, roll_h - layer_h)
        .live_offset(&s.live.roll_offset)
        .virtual_items(Rc::new(items));
    let roll = roll.child(layer).child(notices(s));
    if s.sync_test {
        roll.child(sync_latency(s, keys.width(), roll_h))
    } else {
        roll
    }
}

/// Ein Klick darf sich so weit bewegen (pt), sonst ist es ein Ziehen.
const CLICK_SLOP: f32 = 4.0;

/// Wo die Roll ihre Balken zeichnet: Tasten, Maßstab, Höhe des Viewports, Rand pro Balken.
#[derive(Clone, Copy, Debug)]
pub struct RollGeometry {
    pub keys: KeyLayout,
    pub pps: f32,
    pub roll_h: f32,
    pub inset: f32,
}

/// Die Note unter dem Punkt (`x`, `y`, Punkte im Viewport der Roll) bei der Position `pos`:
/// Index in `notes`, der oberste Balken zuerst (später gezeichnet = oben). Gleiche Geometrie
/// wie [`RollItems::note_bar`].
pub fn note_at(notes: &[RollNote], g: &RollGeometry, pos: f64, x: f32, y: f32) -> Option<usize> {
    let (x, y) = (f64::from(x), f64::from(y));
    let pps = f64::from(g.pps);
    notes.iter().enumerate().rev().find_map(|(i, n)| {
        if !g.keys.range.contains(n.midi) {
            return None;
        }
        let height = f64::from((n.duration * g.pps).max(4.0));
        let bottom = f64::from(g.roll_h) - (f64::from(n.start) - pos) * pps;
        let left = f64::from(g.keys.key_x(n.midi) + g.inset);
        let right = left + f64::from(g.keys.key_w(n.midi) - 2.0 * g.inset);
        ((left..=right).contains(&x) && (bottom - height..=bottom).contains(&y)).then_some(i)
    })
}

/// Was die Roll-Ebene gemountet hat: nur den Ausschnitt um die gezeigte Position
/// ([`RollWindow`]), über `El::virtual_items` (Schritt 17 Teil 3,
/// [[0003-zeitachse-live-bindings]]). Rune fragt [`VirtualItems::version`] einmal pro Frame;
/// wechselt der Abschnitt (Wiedergabe, Ziehen, Seek, Loop-Sprung, Vorzähler), mountet Rune nur
/// die neuen Keys und baut sie mit [`VirtualItems::build`], ohne `view`. Ein Neubau von `view`
/// bringt eine neue Quelle, Rune baut dann alle Items neu (Notennamen, Farben, Zoom).
struct RollItems {
    clock: Arc<dyn Clock>,
    scrub: Scrub,
    visible_s: f64,
    loop_start: Option<f64>,
    /// Zuletzt berechneter Ausschnitt (`Default`: noch keiner).
    window: Cell<RollWindow>,
    notes: Arc<Vec<RollNote>>,
    marks: Vec<ChordMark>,
    keys: KeyLayout,
    layer_h: f32,
    pps: f32,
    inset: f32,
    show_note_names: bool,
    /// Haltepedal (leer: Spur aus oder kein Pedal), siehe [`Self::pedal_bar`].
    pedal: Arc<Vec<PedalSpan>>,
    /// Schild über jedem Pedal-Segment („Ped.“, aus der Texttabelle).
    pedal_mark: &'static str,
}

impl RollItems {
    fn window_now(&self) -> RollWindow {
        let pos = self.scrub.position(self.clock.as_ref());
        let window = RollWindow::at(pos, self.visible_s, self.loop_start);
        let before = self.window.replace(window);
        if before.span_s > 0.0 && before != window {
            crate::perf::roll_switched();
        }
        window
    }

    fn note_bar(&self, note: &RollNote) -> El {
        let (keys, pps, inset) = (&self.keys, self.pps, self.inset);
        let height = (note.duration * pps).max(4.0);
        let width = keys.key_w(note.midi) - inset * 2.0;
        let top = self.layer_h - note.start * pps - height;
        let fill = st::dynamic_bar_rgb(note.look, is_black(note.midi), note.level);
        let mut bar = el()
            .size(width, height)
            .absolute(keys.key_x(note.midi) + inset, top)
            .radius(st::RADIUS_BAR.min(width * 0.5).min(height * 0.5))
            .fill(rgb(fill));
        if st::is_striped(note.look.slot) {
            bar = bar.child(stripes(width, height).absolute(0.0, 0.0));
        }
        if note.edited {
            bar = bar.border(st::EDITED_BAR_BORDER, rgba(st::WHITE, st::EDITED_BAR_ALPHA));
        }
        let (bottom, top_label) = bar_labels(self.show_note_names, note, width, height);
        let color = rgb(st::note_label_rgb(fill));
        if let Some(label) = top_label {
            bar = bar.child(
                row()
                    .w(width)
                    .absolute(0.0, 4.0)
                    .justify_center()
                    .child(text(label).font(st::NOTE_NAME).color(color)),
            );
        }
        if let Some(label) = bottom {
            bar = bar
                .justify_center()
                .items_end()
                .pb(4.0)
                .child(text(label).font(st::NOTE_NAME).color(color));
        }
        bar
    }

    /// Getretenes Pedal: ein eingefasstes Segment in der Spur am rechten Rand, wie eine Note in
    /// der Zeit (der linke Rand gehört den Akkord-Etiketten), oben ein Schild „Ped.“, wenn das
    /// Segment hoch genug ist. Nachtreten ist eine Lücke zwischen zwei Segmenten; Halbpedal ist
    /// blasser.
    fn pedal_bar(&self, span: &PedalSpan) -> El {
        let top = self.layer_h - span.end_s as f32 * self.pps;
        let height = ((span.end_s - span.start_s) as f32 * self.pps).max(2.0);
        let factor = if span.half {
            st::PEDAL_HALF_FACTOR
        } else {
            1.0
        };
        let lane_x = st::PEDAL_TAG_W - st::PEDAL_LANE_W;
        let mut group = el()
            .size(st::PEDAL_TAG_W, height)
            .absolute(
                self.keys.width() - st::PEDAL_TAG_W - st::PEDAL_LANE_INSET,
                top,
            )
            .child(
                el().size(st::PEDAL_LANE_W, height)
                    .absolute(lane_x, 0.0)
                    .radius((st::PEDAL_LANE_W * 0.5).min(height * 0.5))
                    .fill(rgba(st::WHITE, st::PEDAL_FILL_ALPHA * factor))
                    .border(
                        st::PEDAL_BORDER,
                        rgba(st::WHITE, st::PEDAL_BORDER_ALPHA * factor),
                    ),
            );
        if height >= st::PEDAL_TAG_H * 2.0 {
            group = group.child(
                row()
                    .size(st::PEDAL_TAG_W, st::PEDAL_TAG_H)
                    .absolute(0.0, 0.0)
                    .justify_center()
                    .items_center()
                    .radius(st::PEDAL_TAG_H * 0.5)
                    .fill(rgb(st::SURFACE_2))
                    .border(
                        st::PEDAL_BORDER,
                        rgba(st::WHITE, st::PEDAL_BORDER_ALPHA * factor),
                    )
                    .child(
                        text(self.pedal_mark)
                            .font(st::NOTE_NAME)
                            .color(rgba(st::TEXT, 0.5 + 0.5 * factor)),
                    ),
            );
        }
        group
    }

    fn mark_y(&self, mark: &ChordMark) -> f32 {
        self.layer_h - mark.time as f32 * self.pps
    }
}

impl VirtualItems for RollItems {
    fn version(&self) -> u64 {
        // Nur der Abschnitt wechselt ohne `view`; Loop und Zoom bringen eine neue Quelle.
        self.window_now().section as u64
    }

    /// Von hinten nach vorn: Akkord-Linien, Pedal, Balken, Akkord-Etiketten.
    fn keys(&self) -> Vec<String> {
        let window = self.window_now();
        let marks = self.marks.iter().enumerate();
        let lines = marks
            .clone()
            .filter(|(_, m)| window.mounts(m.time, m.time))
            .map(|(i, _)| format!("chord-line-{i}"));
        let pedal = self
            .pedal
            .iter()
            .enumerate()
            .filter(|(_, p)| window.mounts(p.start_s, p.end_s))
            .map(|(i, _)| format!("pedal-{i}"));
        // Der Zoom enthält immer alle sichtbaren Noten; der Filter schützt nur `key_x`.
        let notes = self
            .notes
            .iter()
            .enumerate()
            .filter(|(_, n)| {
                self.keys.range.contains(n.midi)
                    && window.mounts(f64::from(n.start), f64::from(n.start + n.duration))
            })
            .map(|(i, _)| format!("note-{i}"));
        let labels = marks
            .filter(|(_, m)| m.labeled && window.mounts(m.time, m.time))
            .map(|(i, _)| format!("chord-label-{i}"));
        lines.chain(pedal).chain(notes).chain(labels).collect()
    }

    fn build(&self, key: &str) -> El {
        let index = |prefix: &str| {
            key.strip_prefix(prefix)
                .and_then(|i| i.parse::<usize>().ok())
        };
        if let Some(note) = index("note-").and_then(|i| self.notes.get(i)) {
            self.note_bar(note)
        } else if let Some(span) = index("pedal-").and_then(|i| self.pedal.get(i)) {
            self.pedal_bar(span)
        } else if let Some(mark) = index("chord-line-").and_then(|i| self.marks.get(i)) {
            el().size(self.keys.width(), 1.0)
                .absolute(0.0, self.mark_y(mark))
                .fill(rgba(st::WHITE, st::CHORD_MARK_LINE_ALPHA))
        } else if let Some(mark) = index("chord-label-").and_then(|i| self.marks.get(i)) {
            chord_label(mark, self.mark_y(mark))
        } else {
            el()
        }
    }
}

/// Etikett einer Akkord-Markierung am linken Rand, die Unterkante auf der Linie bei `line_y`
/// (es steht also am Beginn des neuen Akkords). Es liegt über den Balken: Eine Fläche fast
/// ohne Durchsicht hält den Namen auf jeder Balkenfarbe lesbar (Test in `style`), die Noten
/// darunter bleiben schwach zu sehen.
fn chord_label(mark: &ChordMark, line_y: f32) -> El {
    row()
        .h(st::CHORD_MARK_H)
        .absolute(4.0, line_y - st::CHORD_MARK_H)
        .px(6.0)
        .items_center()
        .radius(4.0)
        .fill(rgba(st::SURFACE_2, st::CHORD_MARK_BG_ALPHA))
        .child(
            text(&*mark.name)
                .font(st::CHORD_MARK)
                .color(rgb(st::CHORD_MARK_TEXT)),
        )
}

/// Beschriftung eines Balkens: (unten, oben). Wie gehabt nur ab 22 × 24 pt. Notenname unten,
/// wenn Notennamen an sind; Hand-Balken tragen „R“/„L“: ohne Notennamen unten, mit Notennamen
/// oben, aber nur, wenn der Balken für beide hoch genug ist. Blasse Balken (die mitspielende
/// Hand) bleiben ohne Beschriftung.
pub fn bar_labels(
    names: bool,
    note: &RollNote,
    width: f32,
    height: f32,
) -> (Option<&'static str>, Option<&'static str>) {
    if note.look.faded || !st::note_name_fits(width, height) {
        return (None, None);
    }
    let name = names.then_some(note.name);
    let hand = note.look.hand.map(|h| h.letter());
    match (name, hand) {
        (Some(name), Some(hand)) if st::note_name_fits(width, height / 2.0) => {
            (Some(name), Some(hand))
        }
        (Some(name), _) => (Some(name), None),
        (None, hand) => (hand, None),
    }
}

/// Sync-Test: Latenz-Ausgleich groß über der Roll, mit Tastenhinweis.
pub(super) fn sync_latency(s: &State, width: f32, roll_h: f32) -> El {
    let (value, hint) = match s.playing_latency() {
        Some(ms) => (format!("{ms:.0} ms"), s.texts().sound.latency_keys),
        None => ("–".to_owned(), s.texts().sound.latency_no_output),
    };
    let panel = col()
        .key("sync-latency")
        .items_center()
        .gap(2.0)
        .px(24.0)
        .py(14.0)
        .radius(st::RADIUS_SEGMENT)
        .fill(rgba(st::BLACK, 0.55))
        .child(
            text(s.texts().sound.latency)
                .font(st::BODY_MEDIUM)
                .color(rgb(st::TEXT_2)),
        )
        .child(
            text(value)
                .key("sync-latency-value")
                .font(st::CHORD)
                .color(rgb(st::TEXT)),
        )
        .child(text(hint).font(st::SMALL).color(rgb(st::TEXT_3)));
    row()
        .size(width, roll_h * 0.4)
        .absolute(0.0, roll_h * 0.15)
        .justify_center()
        .items_center()
        .child(panel)
}

/// Hinweise oben links über Roll bzw. Startbildschirm (gedämpftes Bernstein).
pub(super) fn notices(s: &State) -> El {
    notice_stack(s).absolute(12.0, 10.0)
}

/// Die Hinweise untereinander (im Fluss, z. B. auf dem Erster-Start-Bildschirm). Beim
/// getrennten MIDI-Ausgang mit „Erneut verbinden“ (ausgegraut mit Tooltip, solange er nicht
/// wieder angeschlossen ist).
pub(super) fn notice_stack(s: &State) -> El {
    let notices = [
        ("song-notice", s.song_notice.as_deref()),
        ("library-notice", s.library_notice.as_deref()),
        ("audio-notice", s.audio_notice.as_deref()),
        ("input-notice", s.input.notice.as_deref()),
        ("output-notice", s.output_notice.as_deref()),
        ("font-notice", s.fonts.notice.as_deref()),
        ("touch-notice", s.tap.notice.as_deref()),
    ];
    let mut stack = col().gap(6.0);
    for (key, notice) in notices {
        if let Some(notice) = notice {
            let mut line = row()
                .key(key)
                .gap(10.0)
                .items_center()
                .px(10.0)
                .py(6.0)
                .radius(st::RADIUS_SEGMENT)
                .fill(rgb(st::NOTICE_BG))
                .child(
                    text(notice)
                        .font(st::BODY_MEDIUM)
                        .color(rgb(st::NOTICE_TEXT)),
                );
            if key == "output-notice" && s.lost_output.is_some() {
                line = line.child(reconnect_button(s));
            }
            stack = stack.child(line);
        }
    }
    stack
}

/// „Erneut verbinden“ im Hinweis zum getrennten MIDI-Ausgang.
fn reconnect_button(s: &State) -> El {
    let btn = el()
        .key("reconnect")
        .role("button")
        .label(s.texts().sound.reconnect)
        .focusable(true)
        .h(24.0)
        .px(10.0)
        .radius(st::RADIUS_SEGMENT)
        .center()
        .border(1.0, rgba(st::NOTICE_TEXT, 0.6))
        .child(
            text(s.texts().sound.reconnect)
                .font(st::BODY_MEDIUM)
                .color(rgb(st::NOTICE_TEXT)),
        );
    let port = s.lost_output.clone().unwrap_or_default();
    if s.lost_output_back() {
        hinted(
            btn.hover(rgba(st::WHITE, st::HOVER_ALPHA))
                .on_press(|s: &mut State| s.reconnect_output()),
            s,
            "reconnect",
            Hint::new(
                (s.texts().sound.port_back)(&port),
                s.texts().sound.port_back_body,
            ),
        )
    } else {
        hinted(
            btn.disabled(true).opacity(0.6),
            s,
            "reconnect",
            Hint::new(
                (s.texts().sound.port_missing)(&port),
                s.texts().sound.port_missing_body,
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(poly: &[[f32; 2]]) -> f32 {
        let n = poly.len();
        (0..n)
            .map(|i| {
                let (a, b) = (poly[i], poly[(i + 1) % n]);
                a[0] * b[1] - b[0] * a[1]
            })
            .sum::<f32>()
            .abs()
            / 2.0
    }

    /// „R“/„L“ wie Notennamen ab 22 × 24 pt; mit Notennamen oben nur bei doppelter Höhe;
    /// blasse Balken und Stimmen ohne Hand ohne Buchstaben.
    #[test]
    fn hand_letters_follow_the_label_rule() {
        let note = |hand, faded| RollNote {
            index: 0,
            edited: false,
            midi: 60,
            name: "C",
            start: 0.0,
            duration: 1.0,
            voice: 0,
            look: st::VoiceLook {
                slot: 0,
                hand,
                faded,
            },
            level: None,
        };
        let r = note(Some(crate::hands::Hand::Right), false);
        assert_eq!(bar_labels(false, &r, 22.0, 24.0), (Some("R"), None));
        assert_eq!(
            bar_labels(false, &r, 21.0, 100.0),
            (None, None),
            "zu schmal"
        );
        assert_eq!(bar_labels(true, &r, 22.0, 40.0), (Some("C"), None));
        assert_eq!(bar_labels(true, &r, 22.0, 48.0), (Some("C"), Some("R")));
        let l = note(Some(crate::hands::Hand::Left), true);
        assert_eq!(bar_labels(false, &l, 40.0, 100.0), (None, None), "blass");
        let plain = note(None, false);
        assert_eq!(bar_labels(false, &plain, 40.0, 100.0), (None, None));
        assert_eq!(bar_labels(true, &plain, 40.0, 100.0), (Some("C"), None));
    }

    /// Streifen bleiben im Balken und decken etwa Breite/Periode der Fläche.
    #[test]
    fn stripes_stay_inside_the_bar() {
        for (w, h) in [(20.0, 100.0), (12.0, 6.0), (40.0, 300.0), (10.0, 10.0)] {
            let bands = stripe_bands(w, h);
            assert!(!bands.is_empty(), "{w}×{h}");
            for p in bands.iter().flatten() {
                assert!(p[0] >= -1e-3 && p[0] <= w + 1e-3, "{p:?}");
                assert!(p[1] >= -1e-3 && p[1] <= h + 1e-3, "{p:?}");
            }
            let covered: f32 = bands.iter().map(|b| area(b)).sum();
            let share = covered / (w * h);
            let expected = st::STRIPE_WIDTH / st::STRIPE_PERIOD;
            assert!((share - expected).abs() < 0.12, "{w}×{h}: {share}");
        }
    }

    /// Treffer in der Roll: Balken wie gezeichnet (Unterkante bei `start`, mindestens 4 pt
    /// hoch), der später gezeichnete gewinnt, daneben und dazwischen nichts.
    #[test]
    fn note_at_finds_the_topmost_bar_under_the_point() {
        let keys = KeyLayout::fit(crate::keys::KeyRange::for_notes([48, 72]), 700.0, 40.0);
        let g = RollGeometry {
            keys,
            pps: 100.0,
            roll_h: 400.0,
            inset: 2.0,
        };
        let note = |index, midi, start, duration| RollNote {
            index,
            edited: false,
            midi,
            name: "C",
            start,
            duration,
            voice: 0,
            look: st::VoiceLook::plain(0),
            level: None,
        };
        // Bei Position 10 s: C4 von 11 bis 12 s (y 200–300), darüber dieselbe Taste ab 11,5 s.
        let notes = [
            note(7, 60, 11.0, 1.0),
            note(8, 60, 11.5, 1.0),
            note(9, 64, 10.0, 0.01),
        ];
        let x = keys.key_x(60) + keys.key_w(60) / 2.0;
        assert_eq!(note_at(&notes, &g, 10.0, x, 290.0), Some(0));
        assert_eq!(
            note_at(&notes, &g, 10.0, x, 240.0),
            Some(1),
            "der obere gewinnt"
        );
        assert_eq!(
            note_at(&notes, &g, 10.0, x, 310.0),
            None,
            "unter dem Beginn"
        );
        assert_eq!(
            note_at(&notes, &g, 10.0, keys.key_x(60) + 1.0, 290.0),
            None,
            "im Rand"
        );
        // Sehr kurze Note: 4 pt hoch, an der Klaviatur.
        let e = keys.key_x(64) + keys.key_w(64) / 2.0;
        assert_eq!(note_at(&notes, &g, 10.0, e, 398.0), Some(2));
        assert_eq!(
            note_at(&notes, &g, 10.5, x, 340.0),
            Some(0),
            "andere Position"
        );
    }
}
