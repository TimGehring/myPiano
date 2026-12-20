//! Fortschrittsleiste mit Loop-Markern.

use super::*;

// ─────────── Fortschrittsleiste ───────────

/// Zeile unter der Bedienleiste: Leiste über den ganzen Song, rechts „Loop T. 24–30“, wenn
/// der Loop an ist.
pub(super) fn progress_row(s: &State, m: &Metrics) -> El {
    let label = s.active_loop().map(|span| {
        let (a, b) = s.bars.bar_numbers(span);
        if a == b {
            format!("Loop T. {a}")
        } else {
            format!("Loop T. {a}–{b}")
        }
    });
    let label_w = if label.is_some() {
        st::LOOP_LABEL_W + 12.0
    } else {
        0.0
    };
    let width = (m.window_w - 2.0 * st::TOOLBAR_PX - label_w).max(100.0);
    let mut r = row()
        .key("progress-row")
        .w_full()
        .h(st::PROGRESS_H)
        .px(st::TOOLBAR_PX)
        .gap(12.0)
        .items_center()
        .fill(rgb(st::SURFACE))
        .border_sides([0.0, 0.0, 1.0, 0.0], rgb(st::BORDER))
        .child(progress_bar(s, width));
    if let Some(label) = label {
        r = r.child(
            text(label)
                .key("loop-label")
                .w(st::LOOP_LABEL_W)
                .font(st::NUMBERS_SMALL)
                .color(rgb(st::ACCENT))
                .truncate(),
        );
    }
    r
}

/// Fortschrittsleiste über den ganzen Song: Taktstriche (jeder 4. Takt volle Höhe), gespielter
/// Teil aufgehellt, Loop-Bereich (an: Akzent, aus: neutral), Positionsmarke. Marke und
/// gespielter Teil bewegen sich nur über `live_offset` (Display-Clock), Striche und Bereich
/// ändern sich nur mit Song, Loop oder Fenstergröße. Klick/Ziehen springt (Seek erst beim
/// Loslassen), Shift+Ziehen zieht einen Loop auf (siehe [`State::progress_drag`]).
pub(super) fn progress_bar(s: &State, width: f32) -> El {
    s.live.set_progress_width(width);
    let h = st::PROGRESS_TRACK_H;
    let duration = s.timeline.duration_s.max(1e-9);
    let x_of = |t: f64| ((t / duration) as f32 * width).clamp(0.0, width);
    let mut bar = el()
        .key("progress")
        .role("slider")
        .label("Position im Song")
        .size(width, h)
        .radius(st::RADIUS_SEGMENT)
        .fill(rgb(st::SURFACE_2))
        .clip_soft(0.0);
    if let Some((span, on)) = s
        .loop_preview
        .map(|l| (l, true))
        .or(s.loop_range.map(|l| (l, s.loop_on)))
    {
        let (x0, x1) = (x_of(span.start), x_of(span.end));
        let (fill, edge) = if on {
            (rgba(st::ACCENT, st::LOOP_FILL_ALPHA), rgb(st::ACCENT))
        } else {
            (rgba(st::WHITE, st::LOOP_OFF_ALPHA), rgb(st::MUTED_ICON))
        };
        bar = bar.child(
            el().key(if on { "loop-on" } else { "loop-off" })
                .size((x1 - x0).max(4.0), h)
                .absolute(x0, 0.0)
                .fill(fill)
                .border_sides([0.0, 2.0, 0.0, 2.0], edge),
        );
    }
    let starts = s.bars.starts();
    let spacing = width / starts.len().max(1) as f32;
    // Nur jeder 2./4./8./… Takt, wenn sie zu eng stehen: Zweierpotenz, damit die Takte 1, 5, 9, …
    // (volle Höhe) dabei bleiben.
    let every =
        ((st::MIN_TICK_GAP / spacing.max(1e-3)).ceil().max(1.0) as usize).next_power_of_two();
    let tick = rgba(st::MUTED_ICON, st::TICK_ALPHA);
    for (i, &t) in starts.iter().enumerate().step_by(every).skip(1) {
        if t >= duration {
            break;
        }
        let tick_h = if i % 4 == 0 { h } else { h * 0.5 };
        bar = bar.child(
            el().size(1.0, tick_h)
                .absolute(x_of(t), h - tick_h)
                .fill(tick),
        );
    }
    // Abschnitte mit eigenem Trennpunkt der Hände: Strich unten über Loop-Bereich und
    // Taktstrichen (Schritt 18).
    for (i, section) in s.song.hand_edits.sections.iter().enumerate() {
        let (x0, x1) = (x_of(section.start), x_of(section.end));
        bar = bar.child(
            el().key(format!("hand-section-{i}"))
                .size((x1 - x0).max(2.0), st::HAND_SECTION_H)
                .absolute(x0, h - st::HAND_SECTION_H)
                .fill(rgb(st::HAND_SECTION)),
        );
    }
    bar.child(
        // Gespielter Teil: so breit wie die Leiste, links daneben; die Marken-Verschiebung
        // schiebt seine rechte Kante genau an die Position (Rest abgeschnitten).
        el().key("progress-played")
            .size(width, h)
            .absolute(-width, 0.0)
            .fill(rgba(st::WHITE, st::PLAYED_ALPHA))
            .live_offset(&s.live.progress_offset),
    )
    .child(
        el().key("progress-marker")
            .size(2.0, h)
            .absolute(-1.0, 0.0)
            .fill(rgb(st::TEXT))
            .live_offset(&s.live.progress_offset),
    )
    .on_drag(|s: &mut State, d: &mut Drag, tx: &mut Tx| {
        let w = d.w.max(1.0);
        let live_only = s.progress_drag(ProgressDrag {
            phase: d.phase,
            at: d.x / w,
            start: d.start_x / w,
            shift: d.press_mods().shift,
            cancelled: d.cancelled(),
        });
        if live_only {
            tx.live_only();
        }
    })
}
