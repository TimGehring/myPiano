use super::*;

/// Die Marke steht bei Position / Dauer × Breite und läuft während der Wiedergabe über das
/// Live-Binding, ohne View-Rebuild.
#[test]
fn progress_marker_follows_playback_without_rebuilds() {
    let mut rt = runtime();
    let width = rect(&rt, "progress")[2];
    rt.update(|s, _| s.seek(6.0));
    rt.frame(0.0);
    assert!(
        (marker_x(&rt) - width * 0.25).abs() < 0.5,
        "{}",
        marker_x(&rt)
    );
    rt.state.toggle_play();
    rt.frame(1.0 / 120.0);
    frames_without_rebuild(&mut rt, 240, 1.0 / 120.0);
    let expected = (rt.state.clock.position() / 24.0) as f32 * width;
    assert!(
        (marker_x(&rt) - expected).abs() < 0.5,
        "{} vs {expected}",
        marker_x(&rt)
    );
    assert!(marker_x(&rt) > width * 0.3);
}

#[test]
fn click_on_the_progress_bar_seeks() {
    let mut rt = runtime();
    let (x, y) = bar_point(&rt, 12.0);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.0);
    assert!((rt.state.clock.position() - 12.0).abs() < 0.05);
    let roll = rt.state.live.roll_offset.get()[1];
    assert!((roll - 12.0 * PX_PER_SECOND).abs() < 6.0, "{roll}");
}

/// Ziehen: Roll und Marke folgen der Maus, die Uhr (und damit der Audio-Thread) bekommt
/// das Seek erst beim Loslassen. Ohne View-Rebuild.
#[test]
fn dragging_previews_and_seeks_only_on_release() {
    let mut rt = runtime();
    rt.state.toggle_play();
    rt.frame(1.0 / 60.0);
    let (x0, y) = bar_point(&rt, 4.0);
    let (x1, _) = bar_point(&rt, 10.0);
    rt.pointer_down(x0, y);
    rt.frame(0.0);
    let builds = rt.state.view_builds.get();
    let mut changes = 0;
    for i in 1..=10 {
        let x = x0 + (x1 - x0) * i as f32 / 10.0;
        rt.pointer_move(x, y);
        let window = roll_window(&rt);
        rt.frame(1.0 / 60.0);
        changes += u32::from(roll_window(&rt) != window);
        assert_mounted_as_the_window_says(&rt);
    }
    let clock_pos = rt.state.clock.position();
    assert!(clock_pos < 1.0, "Uhr noch nicht gesprungen: {clock_pos}");
    assert!((rt.state.shown_position() - 10.0).abs() < 0.05);
    let roll = rt.state.live.roll_offset.get()[1];
    assert!(
        (roll - 10.0 * PX_PER_SECOND).abs() < 6.0,
        "Roll folgt: {roll}"
    );
    assert!(changes >= 1, "4 s → 10 s überquert eine Abschnittsgrenze");
    assert_eq!(
        rt.state.view_builds.get(),
        builds,
        "beim Ziehen kein Neubau, auch über Abschnittsgrenzen"
    );
    rt.pointer_up(x1, y);
    rt.frame(0.0);
    assert!((rt.state.clock.position() - 10.0).abs() < 0.05);
    assert_eq!(rt.state.scrub.get(), None);
    assert!(rt.state.clock.is_playing(), "spielt weiter");
}

/// Shift+Ziehen zieht einen Loop auf, nach außen auf Takte gerundet (test.mid: Takte bei
/// 0, 2, 4, 8, 12 …), und schaltet ihn ein. Wiedergabe bleibt darin.
#[test]
fn shift_drag_sets_a_loop_on_bars() {
    let mut rt = runtime();
    let (x0, y) = bar_point(&rt, 5.0);
    let (x1, _) = bar_point(&rt, 9.0);
    shift(&mut rt, true);
    rt.pointer_down(x0, y);
    rt.pointer_move(x1, y);
    rt.frame(0.0);
    assert_eq!(rt.state.loop_preview, LoopSpan::new(4.0, 12.0));
    assert!(rt.find("loop-on").is_some(), "Vorschau auf der Leiste");
    assert_eq!(rt.state.clock.loop_span(), None, "Uhr erst beim Loslassen");
    rt.pointer_up(x1, y);
    rt.frame(0.0);
    shift(&mut rt, false);
    assert_eq!(rt.state.active_loop(), LoopSpan::new(4.0, 12.0));
    assert_eq!(rt.state.clock.loop_span(), LoopSpan::new(4.0, 12.0));
    assert_eq!(rt.state.clock.position(), 0.0, "Shift+Ziehen springt nicht");

    rt.update(|s, _| s.seek(11.0));
    rt.state.toggle_play();
    for _ in 0..(120 * 3) {
        rt.frame(1.0 / 120.0);
        let pos = rt.state.clock.position();
        assert!((4.0..12.0).contains(&pos), "außerhalb des Loops: {pos}");
    }
    assert!((rt.state.clock.position() - 6.0).abs() < 0.05);
}

#[test]
fn shift_click_loops_one_bar() {
    let mut rt = runtime();
    let (x, y) = bar_point(&rt, 9.0);
    shift(&mut rt, true);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.0);
    assert_eq!(rt.state.active_loop(), LoopSpan::new(8.0, 12.0));
}

/// A/B an der aktuellen Position (auf den nächsten Takt gerundet), L an/aus.
#[test]
fn keys_a_b_and_l_set_and_toggle_the_loop() {
    let mut rt = runtime();
    rt.update(|s, _| s.seek(4.6));
    letter(&mut rt, "a");
    assert_eq!(rt.state.loop_range, LoopSpan::new(4.0, 8.0), "A: ein Takt");
    assert!(!rt.state.loop_on, "A allein schaltet nicht ein");
    assert_eq!(rt.state.clock.loop_span(), None);
    assert!(rt.find("loop-off").is_some());

    rt.update(|s, _| s.seek(13.5));
    letter(&mut rt, "b");
    assert_eq!(rt.state.active_loop(), LoopSpan::new(4.0, 12.0));
    assert_eq!(
        rt.state.clock.position(),
        4.0,
        "hinter B eingeschaltet: zurück auf A"
    );
    assert!(rt.find("loop-on").is_some());

    letter(&mut rt, "L");
    assert!(!rt.state.loop_on);
    assert_eq!(rt.state.clock.loop_span(), None);
    letter(&mut rt, "l");
    assert_eq!(rt.state.clock.loop_span(), LoopSpan::new(4.0, 12.0));

    // B vor A: mindestens ein Takt.
    rt.update(|s, _| s.seek(3.0));
    letter(&mut rt, "b");
    assert_eq!(rt.state.active_loop(), LoopSpan::new(4.0, 8.0));
    // A hinter B: B rückt einen Takt hinter A.
    rt.update(|s, _| s.seek(15.0));
    letter(&mut rt, "a");
    assert_eq!(rt.state.active_loop(), LoopSpan::new(16.0, 20.0));
}

#[test]
fn l_without_a_loop_loops_the_current_bar() {
    let mut rt = runtime();
    rt.update(|s, _| s.seek(9.0));
    letter(&mut rt, "l");
    assert_eq!(rt.state.active_loop(), LoopSpan::new(8.0, 12.0));
}

#[test]
fn arrow_keys_jump_one_bar() {
    let mut rt = runtime();
    key(&mut rt, Key::Right);
    assert_eq!(rt.state.clock.position(), 2.0);
    key(&mut rt, Key::Right);
    key(&mut rt, Key::Right);
    assert_eq!(rt.state.clock.position(), 8.0);
    rt.update(|s, _| s.seek(9.5));
    key(&mut rt, Key::Left);
    assert_eq!(rt.state.clock.position(), 8.0, "Anfang des aktuellen Takts");
    key(&mut rt, Key::Left);
    assert_eq!(rt.state.clock.position(), 4.0, "dann der vorige");
    rt.update(|s, _| s.seek(23.0));
    key(&mut rt, Key::Right);
    assert_eq!(rt.state.clock.position(), 24.0);
    key(&mut rt, Key::Right);
    assert_eq!(rt.state.clock.position(), 24.0, "am Ende bleibt es");
}

/// Hat der Tempo-Regler den Fokus, gehören ← / → ihm (Tasten laufen nach dem Fokus).
#[test]
fn arrows_stay_with_a_focused_slider() {
    let mut rt = runtime();
    let r = rect(&rt, "speed");
    let (x, y) = (r[0] + r[2] * 0.5, r[1] + r[3] * 0.5);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.0);
    let speed = rt.state.speed_pct;
    key(&mut rt, Key::Left);
    assert_eq!(rt.state.clock.position(), 0.0, "kein Takt-Sprung");
    assert!(rt.state.speed_pct < speed, "Regler bewegt");
}

/// Loop bis zum Songende (B = 24 s = Dauer): kein Anhalten am Ende, sondern Umbruch.
#[test]
fn a_loop_at_the_song_end_keeps_playing() {
    let mut rt = runtime();
    rt.update(|s, _| {
        s.set_loop(LoopSpan::new(20.0, 24.0), true);
        s.seek(23.5);
        s.toggle_play();
    });
    for _ in 0..120 {
        rt.frame(1.0 / 120.0);
    }
    assert!(rt.state.clock.is_playing());
    assert!((rt.state.clock.position() - 20.5).abs() < 0.05);
}

#[test]
fn a_new_song_clears_the_loop() {
    let mut rt = runtime();
    rt.update(|s, _| s.set_loop(LoopSpan::new(4.0, 8.0), true));
    rt.update(|s, _| s.open_song(Path::new(FORMAT0_SONG)));
    rt.frame(0.0);
    assert_eq!(rt.state.loop_range, None);
    assert_eq!(rt.state.clock.loop_span(), None);
    assert!(rt.find("loop-on").is_none());
}

#[test]
fn speed_is_clamped_to_25_to_100_percent() {
    let mut s = test_state();
    s.set_speed_pct(10.0);
    assert_eq!(s.clock.speed(), 0.25);
    s.set_speed_pct(150.0);
    assert_eq!(s.clock.speed(), 1.0);
}
