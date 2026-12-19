//! Stimmen-Seitenleiste (offen) und Stimmen-Schiene (eingeklappt).

use super::*;

// ─────────── Seitenleiste ───────────

/// Farbpunkt einer Stimme (gestreift ab Stimme 17, blass, wenn ausgeblendet).
pub(super) fn voice_dot(voice: usize, visible: bool) -> El {
    let alpha = if visible { 1.0 } else { st::HIDDEN_DOT_ALPHA };
    let mut dot = el()
        .size(st::VOICE_DOT, st::VOICE_DOT)
        .radius(3.0)
        .fill(rgba(st::voice_rgb(voice), alpha));
    if st::is_striped(voice) {
        dot = dot.child(stripes(st::VOICE_DOT, st::VOICE_DOT).absolute(0.0, 0.0));
    }
    dot
}

/// Seitenleiste: Kopf mit Zählern, Presets als Segment-Control, scrollende Stimmenliste mit
/// Farbpunkt, Name („…“ + Tooltip), Notenanzahl und Icon-Schaltern Sehen/Hören.
pub(super) fn voice_panel(s: &State, m: &Metrics) -> El {
    let shown = s.mix.iter().filter(|x| x.visible).count();
    let heard = s.mix.iter().filter(|x| x.audible).count();
    let header = col()
        .px(16.0)
        .pt(14.0)
        .pb(12.0)
        .gap(2.0)
        .child(text("Stimmen").font(st::BODY_BOLD).color(rgb(st::TEXT)))
        .child(
            text(format!("{shown} sichtbar · {heard} hörbar"))
                .key("voice-counts")
                .font(st::SMALL)
                .color(rgb(st::TEXT_3)),
        );

    let mut presets = row()
        .key("presets")
        .role("radiogroup")
        .label("Vorauswahl")
        .h(st::SEGMENT_H)
        .mx(16.0)
        .padding(2.0)
        .gap(2.0)
        .radius(st::RADIUS_CONTROL)
        .fill(rgb(st::BG))
        .border(1.0, rgb(st::CONTROL_BORDER));
    for preset in Preset::ALL {
        let selected = preset.mix(&s.song.voices) == s.mix;
        let mut seg = el()
            .key(preset.key())
            .role("radio")
            .label(preset.label())
            .checked(selected)
            .focusable(true)
            .grow(1.0)
            .min_w(0.0)
            .h_full()
            .radius(st::RADIUS_SEGMENT)
            .center()
            .hover(rgba(st::WHITE, st::HOVER_ALPHA))
            .on_press(move |s: &mut State| s.apply_preset(preset))
            .child(
                text(preset.label())
                    .font(st::BODY_MEDIUM)
                    .color(rgb(if selected { st::TEXT } else { st::TEXT_2 }))
                    .truncate(),
            );
        if selected {
            seg = seg.fill(rgb(st::SURFACE_2));
        }
        presets = presets.child(seg);
    }

    let mut list = col().key("voice-list").w_full().px(8.0).py(8.0).gap(2.0);
    for (i, voice) in s.song.voices.iter().enumerate() {
        let mix = s.mix[i];
        let names = col()
            .grow(1.0)
            .min_w(0.0)
            .gap(1.0)
            .child(
                text(voice.name.as_str())
                    .font(st::BODY)
                    .color(rgb(if mix.visible { st::TEXT } else { st::TEXT_2 }))
                    .truncate()
                    .help_when_truncated(voice.name.as_str()),
            )
            .child(
                text(match voice.note_count {
                    1 => "1 Note".to_string(),
                    n => format!("{n} Noten"),
                })
                .font(st::SMALL)
                .color(rgb(st::TEXT_3)),
            );
        let mut line = row()
            .key(format!("voice-{i}"))
            .w_full()
            .h(st::VOICE_ROW_H)
            .pl(10.0)
            .pr(4.0)
            .gap(10.0)
            .items_center()
            .radius(st::RADIUS_CONTROL)
            .child(voice_dot(i, mix.visible))
            .child(names)
            .child(
                icon_toggle(
                    format!("see-{i}"),
                    format!("{} sehen", voice.name),
                    mix.visible,
                    (&icons::EYE, &icons::EYE_OFF),
                    st::TEXT,
                )
                .on_press(move |s: &mut State| s.toggle_visible(i)),
            )
            .child(
                icon_toggle(
                    format!("hear-{i}"),
                    format!("{} hören", voice.name),
                    mix.audible,
                    (&icons::SPEAKER, &icons::SPEAKER_OFF),
                    st::TEXT_2,
                )
                .on_press(move |s: &mut State| s.toggle_audible(i)),
            );
        if mix.visible {
            line = line.fill(rgb(st::SURFACE_2));
        }
        list = list.child(line);
    }
    if s.song.voices.is_empty() {
        list = list.child(
            text(if s.start_screen {
                "Noch kein Song geöffnet"
            } else {
                "Keine Noten im Song"
            })
            .font(st::BODY)
            .color(rgb(st::TEXT_2))
            .px(10.0),
        );
    }
    let mut panel = col()
        .key("voices")
        .w(st::SIDEBAR_W)
        .h(m.body_h)
        .fill(rgb(st::SURFACE))
        .border_sides([0.0, 1.0, 0.0, 0.0], rgb(st::BORDER))
        .child(header);
    // Ohne Song passte die leere Auswahl auf jedes Preset, alle sähen gewählt aus.
    if !s.start_screen {
        panel = panel.child(presets);
    }
    panel.child(
        col()
            .key("voice-scroll")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .mt(8.0)
            .scroll(ScrollSpec::default())
            .child(list),
    )
}

/// Eingeklappte Seitenleiste: Aufklapp-Button und die Farbpunkte der sichtbaren Stimmen
/// (Tooltip mit Name).
pub(super) fn voice_rail(s: &State, m: &Metrics) -> El {
    let window_w = m.window_w;
    let mut dots = col().w_full().items_center().gap(4.0);
    for (i, voice) in s.song.voices.iter().enumerate() {
        if !s.mix[i].visible {
            continue;
        }
        dots = dots.child(
            el().key(format!("rail-dot-{i}"))
                .role("image")
                .label(voice.name.as_str())
                .help(voice.name.as_str())
                .size(28.0, 24.0)
                .center()
                .child(voice_dot(i, true)),
        );
    }
    col()
        .key("voices-rail")
        .w(st::SIDEBAR_COLLAPSED_W)
        .h(m.body_h)
        .pt(10.0)
        .gap(10.0)
        .items_center()
        .fill(rgb(st::SURFACE))
        .border_sides([0.0, 1.0, 0.0, 0.0], rgb(st::BORDER))
        .child(
            icon_button(
                "voices-expand",
                "Stimmen einblenden",
                &icons::SIDEBAR,
                st::SMALL_BTN,
                st::TEXT_2,
            )
            .on_press(move |s: &mut State| s.toggle_sidebar(window_w)),
        )
        .child(
            // `col()`: In einer Zeile würde die Liste quer auf die Höhe des Viewports
            // gestreckt und liefe über sie hinaus, statt zu scrollen.
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(dots),
        )
}
