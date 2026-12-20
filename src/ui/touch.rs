//! iPad-Oberfläche (Schritt 20 Teil 2, `docs/design/ipad-touch.md`, Mockup „iPad quer“):
//! Bedienleiste 64 pt mit Trefferflächen ≥ 44 pt, Fortschrittsleiste 56 pt mit Loop-Griffen,
//! Roll und Klaviatur über die volle Breite, Panel „Stimmen & Üben“ statt Seitenleiste,
//! Tempo als Knopf mit Popover. Nur mit [`State::touch`]; der Mac baut weiter `ui::view`.
//!
//! Nichts hängt an Hover: Tooltips kommen per langem Druck ([`hinted`]), der Lautstärke-Regler
//! per Tipp auf den Wert. Kürzel nennen die Texte nur mit Hardware-Tastatur
//! ([`State::keys_known`]).

use rune::{Align, PointerEvent, Side};

use super::aids::{aids_panel, ramp_section};
use super::sidebar::{Segment, hand_panel, role_of, role_tag, segments};
use super::*;
use crate::bars::LoopEdge;

/// Overlay-Ebene für das Tempo-Popover (über der Roll, unter den Tooltips).
const POPOVER_LAYER: &str = "popovers";

/// Die ganze View auf Touch.
pub(super) fn touch_view(s: &State, m: &Metrics, (w, h): (f32, f32)) -> El {
    let body = if s.welcome_shown() {
        welcome_screen(s, m)
    } else {
        col()
            .w_full()
            .child(touch_progress_row(s, m))
            .child(stage(s, m))
    };
    let mut root = col()
        .w_full()
        .h_full()
        .pt(m.safe[0])
        .pl(m.safe[3])
        .pr(m.safe[1])
        .fill(rgb(st::BG))
        .child(touch_toolbar(s, m))
        .child(body);
    if s.tap.panel_open {
        root = root.child(panel_layer(s, m, (w, h)));
    }
    if s.shortcuts_open {
        root = root.child(shortcuts_overlay(s, (w, h)));
    }
    let root = root.child(
        el().absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .overlay_target(POPOVER_LAYER),
    );
    drop_target(
        root.child(
            el().absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .overlay_target(hint::HINT_LAYER),
        ),
    )
}

// ─────────── Bausteine ───────────

/// Knopf mit Icon, 44 × 44 pt, Radius 10. `look`: Fläche und Rand (`None`: ohne).
fn touch_button(key: &str, label: &str, ic: &'static Icon, color: u32, look: Look) -> El {
    look.apply(
        el().key(key)
            .role("button")
            .label(label)
            .focusable(true)
            .size(st::TOUCH_TARGET, st::TOUCH_TARGET)
            .radius(st::TOUCH_RADIUS)
            .center()
            .child(icon(ic, st::TOUCH_ICON).color(rgb(color))),
    )
}

/// Fläche eines Knopfs: ohne, neutral (surface-2 mit Rand) oder Akzent (an, offen).
#[derive(Clone, Copy, PartialEq)]
enum Look {
    Bare,
    Neutral,
    Accent,
}

impl Look {
    fn apply(self, el: El) -> El {
        match self {
            Look::Bare => el,
            Look::Neutral => el
                .fill(rgb(st::SURFACE_2))
                .border(1.0, rgb(st::CONTROL_BORDER)),
            Look::Accent => el
                .fill(rgb(st::ACCENT_SURFACE))
                .border(1.0, rgb(st::ACCENT_BORDER)),
        }
    }
}

/// Ausgegraut (Bedienungshilfen und Optik), ohne Tipp; der Grund kommt per langem Druck.
fn grayed(el: El) -> El {
    el.disabled(true).opacity(0.6)
}

/// Großer Regler (Griff 28 pt, Spur 6 pt, Fläche 44 pt hoch, volle Breite): Tippen springt,
/// Ziehen folgt dem Finger, gerastet auf `step`. `on_change` bekommt den neuen Wert. Die Breite
/// setzt der Aufrufer (`w_full` in einer Spalte, `grow` in einer Zeile).
pub(super) fn big_slider(
    key: String,
    label: String,
    value: f32,
    (lo, hi): (f32, f32),
    step: f32,
    on_change: impl Fn(&mut State, f32) + 'static,
) -> El {
    let frac = ((value - lo) / (hi - lo).max(1e-6)).clamp(0.0, 1.0);
    let half = st::TOUCH_KNOB / 2.0;
    let track = |fill: u32, grow: f32| {
        el().grow(grow)
            .min_w(0.0)
            .h(st::TOUCH_SLIDER_TRACK_H)
            .radius(st::TOUCH_SLIDER_TRACK_H / 2.0)
            .fill(rgb(fill))
    };
    row()
        .key(key)
        .role("slider")
        .label(label)
        .min_w(0.0)
        .h(st::TOUCH_TARGET)
        .items_center()
        .on_drag(move |s: &mut State, d: &mut Drag, _| {
            if d.cancelled() {
                return;
            }
            let f = ((d.x - half) / (d.w - st::TOUCH_KNOB).max(1.0)).clamp(0.0, 1.0);
            let v = lo + ((f * (hi - lo)) / step).round() * step;
            on_change(s, v.clamp(lo, hi));
        })
        .child(track(st::ACCENT, frac))
        .child(
            el().size(st::TOUCH_KNOB, st::TOUCH_KNOB)
                .radius(half)
                .fill(rgb(st::PRIMARY_BTN))
                .shadow(2.0, 6.0, rgba(st::BLACK, st::TOUCH_KNOB_SHADOW_ALPHA)),
        )
        .child(track(st::CONTROL_BORDER, 1.0 - frac))
}

// ─────────── Bedienleiste ───────────

/// Links ☰ und Titel, Mitte Wiedergabe (fest), rechts Tempo, Keyboard-Chip, „Aa“. Links und
/// rechts wachsen gleich, die Mitte bleibt zentriert; rechts schrumpft nicht unter seinen
/// Inhalt (dann rückt die Mitte, statt dass sich etwas überdeckt).
pub(super) fn touch_toolbar(s: &State, m: &Metrics) -> El {
    let mut bar = row()
        .key("toolbar")
        .w_full()
        .h(st::TOUCH_TOOLBAR_H)
        .px(st::TOUCH_TOOLBAR_PX)
        .gap(12.0)
        .items_center()
        .fill(rgb(st::SURFACE))
        .border_sides([0.0, 0.0, 1.0, 0.0], rgb(st::BORDER))
        .child(touch_file_group(s, m))
        .child(touch_transport(s, m));
    if m.bar != TouchBar::Minimal {
        bar = bar.child(touch_view_group(s, m));
    }
    bar
}

fn panel_button(s: &State) -> El {
    let open = s.tap.panel_open;
    let btn = touch_button(
        "panel-toggle",
        "Stimmen und Üben",
        &icons::PANEL,
        st::TEXT,
        if open { Look::Accent } else { Look::Neutral },
    )
    .role("switch")
    .checked(open)
    .on_press(|s: &mut State| s.toggle_panel());
    hinted(
        btn,
        s,
        "panel-toggle",
        Hint::new(
            "Stimmen & Üben",
            "Stimmen, Übemodus, Trennpunkt, Übe-Hilfen; dazu Öffnen und Zuletzt geöffnet.",
        ),
    )
}

fn touch_file_group(s: &State, m: &Metrics) -> El {
    let mut group = row()
        .key("file-group")
        .grow(1.0)
        .min_w(0.0)
        .gap(10.0)
        .items_center()
        .child(panel_button(s));
    if matches!(m.bar, TouchBar::Full | TouchBar::Compact) {
        let title = text(s.song_title.as_str())
            .key("song-title")
            .font(st::TOUCH_TITLE)
            .color(rgb(st::TEXT))
            .truncate()
            .max_w(st::TOUCH_TITLE_MAX_W);
        let mut names = col().shrink().min_w(0.0).gap(2.0).child(title);
        if !s.start_screen {
            let mut info = row().min_w(0.0).child(
                text(song_info(s))
                    .key("song-info")
                    .font(st::TOUCH_INFO)
                    .color(rgb(st::TEXT_2))
                    .truncate(),
            );
            if let Some(key) = key_info(s) {
                let mut label = text(key)
                    .key("song-key")
                    .font(st::TOUCH_INFO)
                    .color(rgb(st::TEXT_2));
                if s.song.keys.is_estimated() {
                    label = hinted(label, s, "song-key", key_hint());
                }
                info = info.child(label);
            }
            names = names.child(info);
        }
        group = group.child(names);
    }
    group
}

fn no_song_hint(s: &State) -> Hint {
    Hint::new(
        "Kein Song geöffnet",
        if s.keys_known() {
            format!(
                "Öffne zuerst einen Song ({}): im Panel ☰ unter „Songs & Hilfe“.",
                platform::OPEN_KEYS
            )
        } else {
            "Öffne zuerst einen Song: im Panel ☰ unter „Songs & Hilfe“.".to_string()
        },
    )
}

/// Wiedergabe: Zum Anfang, Play/Pause (rund 56 pt), Loop, Warte-Modus, Zeit. Ganz schmal
/// (Split View unter 590 pt) nur Play und Zeit; der Rest steht dann im Panel.
fn touch_transport(s: &State, m: &Metrics) -> El {
    let no_song = s.start_screen;
    let playing = s.clock.is_playing();
    let (play_label, play_icon) = if playing {
        ("Pause", &icons::PAUSE)
    } else {
        ("Play", &icons::PLAY)
    };
    let play = el()
        .key("play")
        .role("button")
        .label(play_label)
        .focusable(true)
        .size(st::TOUCH_PLAY_BTN, st::TOUCH_PLAY_BTN)
        .radius(st::TOUCH_PLAY_BTN / 2.0)
        .center()
        .fill(rgb(st::PRIMARY_BTN))
        .child(icon(play_icon, st::TOUCH_ICON).color(rgb(st::PRIMARY_BTN_TEXT)));
    let play = if no_song {
        hinted_disabled(grayed(play), s, "play", no_song_hint(s))
    } else {
        let label = if s.keys_known() {
            format!("{play_label} (Leertaste)")
        } else {
            play_label.to_string()
        };
        hinted(
            play.on_press(|s: &mut State| s.toggle_play()),
            s,
            "play",
            Hint::short(label),
        )
    };
    let mut time = row().gap(5.0).items_center().child(
        text("0:00")
            .key("time")
            .font(st::TOUCH_TIME)
            .color(rgb(st::TEXT))
            .instant_changes()
            .live_text_reflow(&s.live.time),
    );
    if matches!(m.bar, TouchBar::Full | TouchBar::Compact) {
        time = time.child(
            text(format!("/ {}", s.live.total))
                .key("total-time")
                .font(st::TOUCH_TIME)
                .color(rgb(st::TEXT_3)),
        );
    }
    let group = row().key("transport").gap(10.0).items_center();
    if m.bar == TouchBar::Minimal {
        return group.child(play).child(time.ml(4.0));
    }
    group
        .child(rewind_button(s))
        .child(play)
        .child(loop_button(s))
        .child(touch_wait_button(s))
        .child(time.ml(4.0))
}

fn rewind_button(s: &State) -> El {
    let btn = touch_button(
        "rewind",
        "Zum Anfang",
        &icons::SKIP_BACK,
        st::TEXT_2,
        Look::Bare,
    );
    if s.start_screen {
        hinted_disabled(grayed(btn), s, "rewind", no_song_hint(s))
    } else {
        hinted(
            btn.on_press(|s: &mut State| s.rewind()),
            s,
            "rewind",
            Hint::short("Zum Anfang"),
        )
    }
}

fn loop_button(s: &State) -> El {
    let on = s.loop_on;
    let btn = touch_button(
        "loop",
        "Loop",
        &icons::LOOP,
        if on { st::ACCENT } else { st::TEXT },
        if on { Look::Accent } else { Look::Neutral },
    )
    .role("switch")
    .checked(on);
    if s.start_screen {
        return hinted_disabled(grayed(btn), s, "loop", no_song_hint(s));
    }
    let body = if s.keys_known() {
        "Wiederholt die Takte zwischen A und B (L). Langer Druck auf die Leiste setzt einen \
         Loop, die Griffe A und B verschieben ihn."
    } else {
        "Wiederholt die Takte zwischen A und B. Langer Druck auf die Leiste setzt einen Loop, \
         die Griffe A und B verschieben ihn."
    };
    hinted(
        btn.on_press(|s: &mut State| s.toggle_loop()),
        s,
        "loop",
        Hint::new("Loop", body),
    )
}

/// Warte-Modus wie am Mac (ohne Keyboard ausgegraut, der Grund per langem Druck).
fn touch_wait_button(s: &State) -> El {
    let blocked = s.wait_block().is_some();
    let on = s.wait_active();
    let (color, look) = match (blocked, on) {
        (true, _) => (st::WAIT_DIMMED, Look::Neutral),
        (false, true) => (st::ACCENT, Look::Accent),
        (false, false) => (st::TEXT, Look::Neutral),
    };
    let btn = touch_button("wait", "Warte-Modus", &icons::WAIT, color, look)
        .role("switch")
        .checked(on);
    if blocked {
        hinted_disabled(btn.disabled(true), s, "wait", wait_hint(s))
    } else {
        hinted(
            btn.on_press(|s: &mut State| s.toggle_wait()),
            s,
            "wait",
            wait_hint(s),
        )
    }
}

fn touch_view_group(s: &State, m: &Metrics) -> El {
    let compact = m.bar != TouchBar::Full;
    row()
        .key("view-group")
        .grow(1.0)
        .justify_end()
        .gap(10.0)
        .items_center()
        .child(tempo_button(s, compact))
        .child(touch_chip(s, compact))
        .child(aa_button(s))
}

/// Tempo-Knopf („75 %“, quer mit Tacho): Tipp öffnet das Popover mit großem Regler und
/// „Tempo steigern“.
fn tempo_button(s: &State, compact: bool) -> El {
    let open = s.tap.tempo_open;
    let value = format!("{:.0} %", s.speed_pct);
    let mut btn = row()
        .key("tempo")
        .role("button")
        .label(format!("Tempo {value}"))
        .checked(open)
        .focusable(true)
        .h(st::TOUCH_TARGET)
        .min_w(st::TOUCH_TARGET)
        .px(14.0)
        .gap(8.0)
        .items_center()
        .justify_center()
        .radius(st::TOUCH_RADIUS)
        .on_press(|s: &mut State| s.toggle_tempo());
    btn = if open { Look::Accent } else { Look::Neutral }.apply(btn);
    if !compact {
        btn = btn.child(icon(&icons::GAUGE, 18.0).color(rgb(st::TEXT)));
    }
    let btn = btn.child(
        text(value.as_str())
            .key("speed-value")
            .font(st::TOUCH_TEMPO_TEXT)
            .color(rgb(st::TEXT)),
    );
    let btn = if open {
        btn.portal(POPOVER_LAYER, tempo_popover(s))
    } else {
        btn
    };
    hinted(
        btn,
        s,
        "tempo",
        Hint::new("Tempo", "Übe-Tempo und „Tempo steigern“."),
    )
}

/// Popover unter dem Tempo-Knopf: Wert, großer Regler (25–100 %, 5er-Schritte), „Tempo
/// steigern“. Tipp daneben schließt (modal).
fn tempo_popover(s: &State) -> El {
    col()
        .key("tempo-popover")
        .role("dialog")
        .label("Tempo")
        .w(st::POPOVER_W)
        .padding(16.0)
        .gap(10.0)
        .radius(st::POPOVER_RADIUS)
        .fill(rgb(st::PANEL_BG))
        .border(1.0, rgb(st::PANEL_BORDER))
        .shadow(
            st::PANEL_SHADOW_Y,
            st::PANEL_SHADOW_BLUR,
            rgba(st::BLACK, st::PANEL_SHADOW_ALPHA),
        )
        .modal(true, |s: &mut State| s.close_tempo())
        .child(
            row()
                .w_full()
                .items_center()
                .child(
                    text("Tempo")
                        .font(st::PANEL_HEADING)
                        .color(rgb(st::TEXT))
                        .grow(1.0),
                )
                .child(
                    text(format!("{:.0} %", s.speed_pct))
                        .key("tempo-value")
                        .font(st::TOUCH_TIME)
                        .color(rgb(st::TEXT)),
                ),
        )
        .child(
            big_slider(
                "speed".into(),
                format!("Tempo {:.0} %", s.speed_pct),
                s.speed_pct,
                (25.0, 100.0),
                5.0,
                |s: &mut State, v| s.set_speed_pct(v),
            )
            .w_full(),
        )
        .child(el().w_full().h(1.0).my(4.0).fill(rgb(st::CONTROL_BORDER)))
        .child(ramp_section(s))
        .anchored("tempo", Side::Bottom, Align::End, st::POPOVER_GAP)
}

/// Keyboard-Chip, 44 pt hoch, Zustände wie am Mac; kompakt nur Punkt und Icon.
fn touch_chip(s: &State, compact: bool) -> El {
    let state = s.chip_state();
    let look = super::menus::chip_look(&state);
    let (main, suffix) = chip_text(&state);
    let full = match suffix {
        Some(rest) => format!("{main} – {rest}"),
        None => main.clone(),
    };
    let mut chip = row()
        .key("device")
        .role("button")
        .label(format!("MIDI-Keyboard und Klangquelle: {full}"))
        .focusable(true)
        .h(st::TOUCH_TARGET)
        .min_w(st::TOUCH_TARGET)
        .gap(8.0)
        .px(12.0)
        .items_center()
        .radius(st::TOUCH_RADIUS)
        .fill(rgb(look.bg))
        .border(1.0, rgb(look.border))
        .on_press(|s: &mut State, tx: &mut Tx| {
            s.refresh_fonts();
            tx.popup_menu(device_menu(s), "device", |s: &mut State, picked, tx| {
                if let Some(id) = picked {
                    pick_device_menu(s, id, tx);
                }
            });
        })
        .child(
            el().key("device-dot")
                .size(st::CHIP_DOT, st::CHIP_DOT)
                .radius(st::CHIP_DOT / 2.0)
                .fill(rgb(look.dot)),
        );
    if compact {
        chip = chip.child(
            icon(&icons::KEYBOARD, st::TOUCH_ICON)
                .key("device-icon")
                .color(rgb(look.text)),
        );
    } else {
        chip = chip.child(
            text(full.as_str())
                .key("device-name")
                .font(st::BODY)
                .color(rgb(look.text))
                .truncate()
                .max_w(st::DEVICE_MAX_W),
        );
    }
    hinted(chip, s, "device", chip_hint(&state))
}

/// „Aa“: Menü wie am Mac (Notennamen, Akkorde in der Roll).
fn aa_button(s: &State) -> El {
    let on = s.show_note_names || s.show_chord_marks;
    let btn = el()
        .key("view-menu")
        .role("button")
        .label("Beschriftung")
        .focusable(true)
        .size(st::TOUCH_TARGET, st::TOUCH_TARGET)
        .radius(st::TOUCH_RADIUS)
        .center()
        .on_press(|s: &mut State, tx: &mut Tx| {
            tx.popup_menu(view_menu(s), "view-menu", |s: &mut State, picked, _| {
                if let Some(id) = picked {
                    pick_view_menu(s, id);
                }
            });
        })
        .child(text("Aa").font(st::TOUCH_AA).color(rgb(if on {
            st::TEXT
        } else {
            st::MUTED_ICON
        })));
    hinted(
        if on { Look::Neutral } else { Look::Bare }.apply(btn),
        s,
        "view-menu",
        Hint::new(
            "Beschriftung",
            "Notennamen und Akkorde in der Roll ein- oder ausblenden.",
        ),
    )
}

// ─────────── Fortschrittsleiste ───────────

/// Fortschrittsleiste 56 pt: Spur 28 pt (Taktstriche, Loop-Bereich, gespielter Teil, Marke wie
/// am Mac) in einer 44 pt hohen Fläche, darauf die Griffe A und B. Tippen springt (Seek beim
/// Loslassen), langer Druck setzt einen Loop über zwei Takte.
pub(super) fn touch_progress_row(s: &State, m: &Metrics) -> El {
    let width = (m.window_w - 2.0 * st::TOUCH_PROGRESS_PX).max(100.0);
    row()
        .key("progress-row")
        .w_full()
        .h(st::TOUCH_PROGRESS_H)
        .px(st::TOUCH_PROGRESS_PX)
        .items_center()
        .fill(rgb(st::SURFACE))
        .border_sides([0.0, 0.0, 1.0, 0.0], rgb(st::BORDER))
        .child(touch_progress_bar(s, width))
}

fn touch_progress_bar(s: &State, width: f32) -> El {
    s.live.set_progress_width(width);
    let h = st::TOUCH_TRACK_H;
    let area_h = st::TOUCH_TARGET;
    let top = (area_h - h) / 2.0;
    let duration = s.timeline.duration_s.max(1e-9);
    let x_of = move |t: f64| ((t / duration) as f32 * width).clamp(0.0, width);
    let mut track = el()
        .key("progress")
        .size(width, h)
        .absolute(0.0, top)
        .radius(st::TOUCH_TRACK_RADIUS)
        .fill(rgb(st::SURFACE_2))
        .clip_soft(0.0);
    let shown = s
        .loop_preview
        .map(|l| (l, true))
        .or(s.loop_range.map(|l| (l, s.loop_on)));
    if let Some((span, on)) = shown {
        let (x0, x1) = (x_of(span.start), x_of(span.end));
        let fill = if on {
            rgba(st::ACCENT, st::LOOP_FILL_ALPHA)
        } else {
            rgba(st::WHITE, st::LOOP_OFF_ALPHA)
        };
        track = track.child(
            el().key(if on { "loop-on" } else { "loop-off" })
                .size((x1 - x0).max(4.0), h)
                .absolute(x0, 0.0)
                .fill(fill),
        );
    }
    let starts = s.bars.starts();
    let spacing = width / starts.len().max(1) as f32;
    let every =
        ((st::MIN_TICK_GAP / spacing.max(1e-3)).ceil().max(1.0) as usize).next_power_of_two();
    let tick = rgba(st::MUTED_ICON, st::TICK_ALPHA);
    for (i, &t) in starts.iter().enumerate().step_by(every).skip(1) {
        if t >= duration {
            break;
        }
        let tick_h = if i % 4 == 0 { h } else { h * 0.5 };
        track = track.child(
            el().size(1.0, tick_h)
                .absolute(x_of(t), h - tick_h)
                .fill(tick),
        );
    }
    for (i, section) in s.song.hand_edits.sections.iter().enumerate() {
        let (x0, x1) = (x_of(section.start), x_of(section.end));
        track = track.child(
            el().key(format!("hand-section-{i}"))
                .size((x1 - x0).max(2.0), st::HAND_SECTION_H)
                .absolute(x0, h - st::HAND_SECTION_H)
                .fill(rgb(st::HAND_SECTION)),
        );
    }
    let track = track.child(
        el().key("progress-played")
            .size(width, h)
            .absolute(-width, 0.0)
            .fill(rgba(st::WHITE, st::PLAYED_ALPHA))
            .live_offset(&s.live.progress_offset),
    );
    // Die Fläche (44 pt) ist das Bedienelement, die Spur (28 pt) nur das Bild.
    let mut area = el()
        .key("progress-area")
        .role("slider")
        .label("Position im Song")
        .size(width, area_h)
        .child(track)
        .child(
            // Marke etwas höher als die Spur (Mockup), in der Fläche statt im Clip der Spur.
            el().key("progress-marker")
                .size(3.0, h + 8.0)
                .absolute(-1.5, top - 4.0)
                .radius(1.5)
                .fill(rgb(st::PRIMARY_BTN))
                .live_offset(&s.live.progress_offset),
        )
        .on_drag(|s: &mut State, d: &mut Drag, tx: &mut Tx| {
            let w = d.w.max(1.0);
            let live_only = s.progress_drag(ProgressDrag {
                phase: d.phase,
                at: d.x / w,
                start: d.start_x / w,
                shift: false,
                cancelled: d.cancelled(),
            });
            if live_only {
                tx.live_only();
            }
        })
        .on_long_press(|s: &mut State, p: PointerEvent, _| s.loop_at_press(p.x / p.w.max(1.0)));
    if !s.start_screen
        && let Some((span, on)) = shown
    {
        area = area
            .child(loop_handle(LoopEdge::Start, x_of(span.start), width, on))
            .child(loop_handle(LoopEdge::End, x_of(span.end), width, on));
    }
    area
}

/// Griff A oder B: sichtbar 18 × 34 pt, Trefferfläche 44 × 44 pt um die Kante. Ziehen
/// verschiebt die Kante, gerastet auf Takte. Auch nach langem Halten (dann über
/// `on_long_press_drag`, sonst setzte der lange Druck der Leiste einen neuen Loop).
fn loop_handle(edge: LoopEdge, x: f32, width: f32, on: bool) -> El {
    let (key, caption, label) = match edge {
        LoopEdge::Start => ("loop-handle-a", "A", "Loop-Beginn A"),
        LoopEdge::End => ("loop-handle-b", "B", "Loop-Ende B"),
    };
    let left = x - st::TOUCH_TARGET / 2.0;
    let at = move |d: &Drag| (left + d.x) / width.max(1.0);
    let (fill, text_color) = if on {
        (st::ACCENT, st::BG)
    } else {
        (st::MUTED_ICON, st::BG)
    };
    el().key(key)
        .role("slider")
        .label(label)
        .size(st::TOUCH_TARGET, st::TOUCH_TARGET)
        .absolute(left, 0.0)
        .center()
        .on_drag(move |s: &mut State, d: &mut Drag, _| {
            s.loop_handle_drag(edge, d.phase, at(d), d.cancelled())
        })
        .on_long_press_drag(move |s: &mut State, d: &mut Drag, _| {
            s.loop_handle_drag(edge, d.phase, at(d), d.cancelled())
        })
        .child(
            el().size(st::LOOP_HANDLE_W, st::LOOP_HANDLE_H)
                .radius(st::LOOP_HANDLE_W / 2.0)
                .center()
                .fill(rgb(fill))
                .child(
                    text(caption)
                        .font(st::LOOP_HANDLE_TEXT)
                        .color(rgb(text_color)),
                ),
        )
}

// ─────────── Panel „Stimmen & Üben“ ───────────

/// Abdunklung über dem ganzen Fenster und das Panel darüber (links 12 pt, oben unter der
/// Fortschrittsleiste, unten 12 pt Abstand, 380 pt breit). Tipp auf die Abdunklung oder ×
/// schließt.
fn panel_layer(s: &State, m: &Metrics, (w, h): (f32, f32)) -> El {
    let top = m.safe[0] + st::TOUCH_TOOLBAR_H + st::TOUCH_PROGRESS_H + st::PANEL_MARGIN;
    let bottom = st::PANEL_MARGIN.max(m.safe[2]);
    let panel_w = st::PANEL_W.min(w - 2.0 * st::PANEL_MARGIN);
    let panel_h = (h - top - bottom).max(120.0);
    el().key("panel-layer")
        .absolute(0.0, 0.0)
        .size(w, h)
        .child(
            el().key("panel-scrim")
                .absolute(0.0, 0.0)
                .size(w, h)
                .fill(rgba(st::BLACK, st::TOUCH_SCRIM_ALPHA)),
        )
        .child(
            voices_panel(s, m, panel_w, panel_h)
                .absolute(m.safe[3] + st::PANEL_MARGIN, top)
                .modal(true, |s: &mut State| s.close_panel()),
        )
}

fn voices_panel(s: &State, m: &Metrics, w: f32, h: f32) -> El {
    let header = row()
        .w_full()
        .items_center()
        .child(
            text("Stimmen & Üben")
                .font(st::PANEL_HEADING)
                .color(rgb(st::TEXT))
                .grow(1.0),
        )
        .child(
            el().key("panel-close")
                .role("button")
                .label("Schließen")
                .focusable(true)
                .size(st::TOUCH_TARGET, st::TOUCH_TARGET)
                .radius(st::TOUCH_TARGET / 2.0)
                .center()
                .fill(rgb(st::PANEL_CLOSE_BG))
                .on_press(|s: &mut State| s.close_panel())
                .child(icon(&icons::CLOSE, 18.0).color(rgb(st::TEXT))),
        );
    let c = Ctl::TOUCH;
    let mut content = col()
        .key("panel-content")
        .w_full()
        .gap(st::PANEL_GAP)
        .child(menu_row(s));
    if m.bar == TouchBar::Minimal && !s.start_screen {
        content = content.child(playback_rows(s));
    }
    if !s.start_screen
        && let Some(hands) = hand_panel(c, s)
    {
        content = content.child(hands);
    }
    content = content.child(voice_section(s));
    if !s.start_screen {
        content = content.child(aids_panel(c, s));
    }
    col()
        .key("voices")
        .role("dialog")
        .label("Stimmen & Üben")
        .size(w, h)
        .padding(st::PANEL_PAD)
        .gap(st::PANEL_GAP)
        .radius(st::PANEL_RADIUS)
        .fill(rgb(st::PANEL_BG))
        .border(1.0, rgb(st::PANEL_BORDER))
        .shadow(
            st::PANEL_SHADOW_Y,
            st::PANEL_SHADOW_BLUR,
            rgba(st::BLACK, st::PANEL_SHADOW_ALPHA),
        )
        .child(header)
        .child(
            col()
                .key("panel-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(content),
        )
}

/// „Songs & Hilfe“: das Menü wie unter Windows (Öffnen, Zuletzt geöffnet, Erste Schritte).
fn menu_row(s: &State) -> El {
    let btn = row()
        .key("app-menu")
        .role("button")
        .label("Songs und Hilfe")
        .focusable(true)
        .w_full()
        .h(st::TOUCH_TARGET)
        .px(12.0)
        .gap(10.0)
        .items_center()
        .radius(st::TOUCH_RADIUS)
        .fill(rgb(st::SURFACE_2))
        .border(1.0, rgb(st::CONTROL_BORDER))
        .on_press(|s: &mut State, tx: &mut Tx| {
            tx.popup_menu(app_menu(s), "app-menu", |s: &mut State, picked, tx| {
                if let Some(id) = picked {
                    pick_app_menu(s, id, tx);
                }
            });
        })
        .child(icon(&icons::FOLDER, st::TOUCH_ICON).color(rgb(st::TEXT_2)))
        .child(
            text("Songs & Hilfe")
                .font(st::TOUCH_BODY_MEDIUM)
                .color(rgb(st::TEXT))
                .grow(1.0),
        )
        .child(
            text("Öffnen, Zuletzt geöffnet …")
                .font(st::TOUCH_SMALL)
                .color(rgb(st::TEXT_3)),
        );
    hinted(
        btn,
        s,
        "app-menu",
        Hint::new(
            "Songs & Hilfe",
            "Song öffnen, zuletzt geöffnete Songs, Erste Schritte.",
        ),
    )
}

/// Ganz schmale Leiste (Split View unter 590 pt): was dort fehlt, steht hier.
fn playback_rows(s: &State) -> El {
    col()
        .key("panel-playback")
        .w_full()
        .gap(8.0)
        .child(
            row()
                .w_full()
                .gap(10.0)
                .items_center()
                .child(rewind_button(s))
                .child(loop_button(s))
                .child(touch_wait_button(s))
                .child(el().grow(1.0))
                .child(touch_chip(s, true))
                .child(aa_button(s)),
        )
        .child(
            row()
                .w_full()
                .gap(10.0)
                .items_center()
                .child(
                    text(format!("Tempo {:.0} %", s.speed_pct))
                        .font(st::TOUCH_LABEL)
                        .color(rgb(st::TEXT_2))
                        .w(96.0),
                )
                .child(
                    big_slider(
                        "speed".into(),
                        format!("Tempo {:.0} %", s.speed_pct),
                        s.speed_pct,
                        (25.0, 100.0),
                        5.0,
                        |s: &mut State, v| s.set_speed_pct(v),
                    )
                    .grow(1.0),
                ),
        )
}

/// Stimmen: Zähler, Presets, Zeilen (56 pt).
fn voice_section(s: &State) -> El {
    let shown = s.mix.iter().filter(|x| x.visible).count();
    let heard = s.mix.iter().filter(|x| x.sounds()).count();
    let mut section = col().key("voice-section").w_full().gap(6.0).child(
        row()
            .w_full()
            .items_center()
            .child(
                text("Stimmen")
                    .font(st::TOUCH_LABEL)
                    .color(rgb(st::TEXT_3))
                    .grow(1.0),
            )
            .child(
                text(format!("{shown} sichtbar · {heard} hörbar"))
                    .key("voice-counts")
                    .font(st::TOUCH_SMALL)
                    .color(rgb(st::TEXT_3)),
            ),
    );
    if !s.start_screen {
        section = section.child(segments(
            Ctl::TOUCH,
            "presets",
            "Vorauswahl",
            Preset::ALL
                .iter()
                .enumerate()
                .map(|(i, &preset)| {
                    let pick: fn(&mut State, usize) = |s, i| s.apply_preset(Preset::ALL[i]);
                    let selected = preset
                        .mix(&s.song.voices)
                        .iter()
                        .map(|m| m.choice())
                        .eq(s.mix.iter().map(|m| m.choice()));
                    Segment {
                        key: preset.key(),
                        label: preset.label(),
                        selected,
                        action: pick,
                        arg: i,
                    }
                })
                .collect(),
        ));
    }
    let looks = voice_looks(&s.song, HandMode::Both);
    let mut list = col().key("voice-list").w_full().gap(6.0);
    for (i, &look) in looks.iter().enumerate().take(s.song.voices.len()) {
        list = list.child(voice_row(s, i, look));
    }
    if s.song.voices.is_empty() {
        list = list.child(
            text(if s.start_screen {
                "Noch kein Song geöffnet"
            } else {
                "Keine Noten im Song"
            })
            .font(st::TOUCH_BODY)
            .color(rgb(st::TEXT_2)),
        );
    }
    section.child(list)
}

/// Eine Stimmen-Zeile (56 pt): Farbquadrat, Name und Notenanzahl, DU/APP, Auge, Lautstärke-
/// Knopf mit Wert. Tipp auf den Wert klappt darunter den großen Regler auf (Akzentrand),
/// Doppeltipp schaltet stumm.
fn voice_row(s: &State, i: usize, look: st::VoiceLook) -> El {
    let voice = &s.song.voices[i];
    let mix = s.mix[i];
    let open = s.tap.volume_open == Some(i);
    let alpha = if mix.visible {
        1.0
    } else {
        st::HIDDEN_DOT_ALPHA
    };
    let mut dot = el()
        .size(st::TOUCH_VOICE_DOT, st::TOUCH_VOICE_DOT)
        .radius(3.0)
        .fill(rgba(st::look_rgb(look), alpha));
    if st::is_striped(look.slot) {
        dot = dot.child(stripes(st::TOUCH_VOICE_DOT, st::TOUCH_VOICE_DOT).absolute(0.0, 0.0));
    }
    let names = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(1.0)
        .child(
            text(voice.name.as_str())
                .font(st::TOUCH_BODY_MEDIUM)
                .color(rgb(if mix.visible { st::TEXT } else { st::TEXT_2 }))
                .truncate(),
        )
        .child(
            text(match voice.note_count {
                1 => "1 Note".to_string(),
                n => format!("{n} Noten"),
            })
            .font(st::TOUCH_SMALL)
            .color(rgb(st::TEXT_3)),
        );
    let mut line = row()
        .w_full()
        .h(if open { 36.0 } else { st::TOUCH_VOICE_ROW_H })
        .gap(12.0)
        .items_center()
        .child(dot)
        .child(names);
    if let Some(role) = role_of(s.hand_mode, voice) {
        line = line.child(role_tag(i, role, look));
    }
    let (eye, eye_color) = if mix.visible {
        (&icons::EYE, st::TEXT)
    } else {
        (&icons::EYE_OFF, st::MUTED_ICON)
    };
    let see_key = format!("see-{i}");
    let see = touch_button(
        &see_key,
        &format!("{} sehen", voice.name),
        eye,
        eye_color,
        Look::Bare,
    )
    .role("switch")
    .checked(mix.visible)
    .on_press(move |s: &mut State| s.toggle_visible(i));
    let line = line
        .child(hinted(
            see,
            s,
            &see_key,
            Hint::short(if mix.visible {
                "Ausblenden"
            } else {
                "Einblenden"
            }),
        ))
        .child(volume_button(s, i, mix, open));
    let row_fill = if mix.visible || open {
        Some(st::PANEL_ROW_BG)
    } else {
        None
    };
    let mut item = col()
        .key(format!("voice-{i}"))
        .w_full()
        .px(10.0)
        .radius(st::PANEL_ROW_RADIUS)
        .on_background_press(move |s: &mut State| s.tap_voice_row(i))
        .child(line);
    if let Some(fill) = row_fill {
        item = item.fill(rgb(fill));
    }
    if open {
        item = item
            .py(10.0)
            .gap(10.0)
            .border(1.0, rgb(st::ACCENT_BORDER))
            .child(volume_slider_row(s, i, voice.name.as_str(), mix));
    }
    item
}

/// Lautstärke-Knopf mit Wert („100“, stumm „stumm“), 56 × 44 pt; offen in Akzent.
fn volume_button(s: &State, i: usize, mix: crate::song::mix::VoiceMix, open: bool) -> El {
    let key = format!("volume-value-{i}");
    let caption = if mix.audible {
        mix.volume_pct.to_string()
    } else {
        "stumm".to_string()
    };
    let label = if mix.audible {
        format!("Lautstärke {} %", mix.volume_pct)
    } else {
        "Stumm".to_string()
    };
    let btn = el()
        .key(key.as_str())
        .role("button")
        .label(label)
        .checked(open)
        .focusable(true)
        .size(st::TOUCH_VOLUME_BTN_W, st::TOUCH_TARGET)
        .radius(st::TOUCH_RADIUS)
        .center()
        .on_press(move |s: &mut State| s.toggle_volume(i))
        .on_double_press(move |s: &mut State| s.toggle_audible(i))
        .child(text(caption).font(st::TOUCH_VALUE).color(rgb(if open {
            st::ACCENT_TEXT
        } else if mix.audible {
            st::HINT_TEXT
        } else {
            st::MUTED_ICON
        })));
    let btn = if open { Look::Accent } else { Look::Neutral }.apply(btn);
    hinted(
        btn,
        s,
        &key,
        Hint::new(
            "Lautstärke",
            "Tippen: Regler auf und zu. Doppeltippen: stumm oder wieder hörbar.",
        ),
    )
}

/// Unter der Zeile: Lautsprecher (Tipp: stumm/hörbar), großer Regler 0–100 % in 5er-Schritten,
/// Lautsprecher mit Wellen.
fn volume_slider_row(s: &State, i: usize, name: &str, mix: crate::song::mix::VoiceMix) -> El {
    let (speaker, color) = if mix.audible {
        (&icons::SPEAKER, st::TEXT_2)
    } else {
        (&icons::SPEAKER_OFF, st::MUTED_ICON)
    };
    let hear_key = format!("hear-{i}");
    let hear = touch_button(
        &hear_key,
        &format!("{name} hören"),
        speaker,
        color,
        Look::Bare,
    )
    .role("switch")
    .checked(mix.sounds())
    .on_press(move |s: &mut State| s.toggle_audible(i));
    let slider = big_slider(
        format!("volume-{i}"),
        format!("{name} Lautstärke {} %", mix.volume_pct),
        f32::from(mix.volume_pct),
        (0.0, 100.0),
        5.0,
        move |s: &mut State, v| s.set_voice_volume(i, v),
    );
    let slider = if mix.audible {
        slider
    } else {
        slider.opacity(0.45)
    };
    row()
        .key(format!("volume-row-{i}"))
        .w_full()
        .gap(8.0)
        .items_center()
        .child(hinted(
            hear,
            s,
            &hear_key,
            Hint::short(if mix.audible {
                "Stumm schalten"
            } else {
                "Wieder hören"
            }),
        ))
        .child(slider.grow(1.0))
        .child(icon(&icons::SPEAKER_LOUD, 18.0).color(rgb(st::TEXT_2)))
}
