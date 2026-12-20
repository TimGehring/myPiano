//! Startbildschirm mit den zuletzt geöffneten Songs.

use super::*;

// ─────────── Startbildschirm ───────────

/// Statt der Roll, solange kein Song offen ist: Überschrift mit „Öffnen…“, Hinweis auf
/// Drag-and-drop und die zuletzt geöffneten Songs (scrollt, wenn sie nicht passen). Fehlende
/// Dateien ausgegraut mit „nicht gefunden“ und Entfernen-Button.
pub(super) fn start_screen(s: &State, m: &Metrics) -> El {
    let panel_w = st::START_PANEL_W.min(m.stage_w - 48.0).max(200.0);
    let panel_h = (m.roll_h - 48.0).max(0.0);
    let header = row()
        .w_full()
        .gap(12.0)
        .items_center()
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(
                    text("Zuletzt geöffnet")
                        .font(st::HEADING)
                        .color(rgb(st::TEXT)),
                )
                .child(
                    text(if s.touch {
                        "Song wählen oder öffnen"
                    } else {
                        "Song wählen, öffnen oder eine MIDI-Datei ins Fenster ziehen"
                    })
                    .key("drop-hint")
                    .font(st::SMALL)
                    .color(rgb(st::TEXT_3))
                    .truncate(),
                ),
        )
        .child(open_button(s, "start-open", Some("Öffnen…")));
    let mut list = col().key("recent-list").w_full().gap(4.0);
    for (i, item) in s.recent.iter().enumerate() {
        list = list.child(recent_row(s, i, item));
    }
    if s.recent.is_empty() {
        list = list.child(
            el().key("recent-empty")
                .w_full()
                .h(st::RECENT_ROW_H)
                .px(12.0)
                .items_center()
                .radius(st::RADIUS_CONTROL)
                .border(1.0, rgb(st::BORDER))
                .child(
                    text("Noch keine Songs geöffnet")
                        .font(st::BODY)
                        .color(rgb(st::TEXT_2)),
                ),
        );
    }
    let panel = col().w(panel_w).h(panel_h).gap(16.0).child(header).child(
        col()
            .key("recent-scroll")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec::default())
            .child(list),
    );
    el().key("start-screen")
        .size(m.stage_w, m.roll_h)
        .fill(rgb(st::SURFACE))
        .radius(st::RADIUS_CONTROL)
        .clip_soft(0.0)
        .justify_center()
        .pt(24.0)
        .child(panel)
        .child(notices(s))
}

/// Ein Song der Liste: Titel über Dauer und „zuletzt geübt vor …“. Klick öffnet ihn; fehlt die
/// Datei, ist die Zeile ausgegraut und hat stattdessen „nicht gefunden“ und Entfernen.
pub(super) fn recent_row(s: &State, i: usize, item: &RecentItem) -> El {
    let title_color = if item.missing { st::TEXT_3 } else { st::TEXT };
    let names = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(
            text(item.title.as_str())
                .font(st::BODY_MEDIUM)
                .color(rgb(title_color))
                .truncate()
                .help_when_truncated(item.title.as_str()),
        )
        .child(
            text(item.detail.as_str())
                .font(st::SMALL)
                .color(rgb(st::TEXT_3))
                .truncate(),
        );
    let line = row()
        .key(format!("recent-{i}"))
        .w_full()
        .h(if s.touch {
            st::TOUCH_VOICE_ROW_H
        } else {
            st::RECENT_ROW_H
        })
        .pl(12.0)
        .pr(6.0)
        .gap(10.0)
        .items_center()
        .radius(st::RADIUS_CONTROL)
        .child(names);
    if item.missing {
        let key = item.key.clone();
        let row_key = format!("recent-{i}");
        let line = line
            .border(1.0, rgb(st::BORDER))
            .child(
                text("nicht gefunden")
                    .key(format!("recent-missing-{i}"))
                    .font(st::SMALL)
                    .color(rgb(st::TEXT_3)),
            )
            .child(
                icon_button(
                    s,
                    format!("recent-remove-{i}"),
                    format!("{} aus der Liste entfernen", item.title),
                    &icons::CLOSE,
                    if s.touch {
                        st::TOUCH_TARGET
                    } else {
                        st::SMALL_BTN
                    },
                    st::TEXT_2,
                )
                .on_press(move |s: &mut State| s.forget_recent(&key)),
            );
        // Nicht klickbar: Der Tooltip sagt, warum und was zu tun ist.
        hinted(
            line,
            s,
            &row_key,
            Hint::new(
                "Datei nicht gefunden",
                "Sie wurde verschoben oder gelöscht. Entferne sie mit × aus der Liste oder öffne \
                 sie neu über „Öffnen…“.",
            ),
        )
    } else {
        let path = item.path.clone();
        line.role("button")
            .label(format!("{} öffnen", item.title))
            .focusable(true)
            .fill(rgb(st::SURFACE_2))
            .hover(rgba(st::WHITE, st::HOVER_ALPHA))
            .on_press(move |s: &mut State| s.open_song(&path))
    }
}
