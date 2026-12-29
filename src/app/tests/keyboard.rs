use super::*;

/// Mit Warte-Schalter und Gerät (langer Name) passt die Bedienleiste in jeder Breite ab
/// dem kleinsten Fenster: Wiedergabe-Gruppe und Tempo-Regler überlappen nie, und rechts
/// läuft nichts aus dem Fenster.
#[test]
fn the_toolbar_fits_with_a_keyboard_at_every_width() {
    let mut rt = runtime();
    // macOS-Layout (Ampel, natives Menü), auf jedem System; Windows prüft
    // `the_toolbar_leaves_room_for_the_caption_buttons`.
    rt.update(|s, _| s.native_menu = true);
    rt.set_chrome_insets(rune::ChromeInsets::new(70.0, 0.0, style::TOOLBAR_H));
    let _keyboard = plug(&mut rt, &["Ein sehr langer Name für ein MIDI-Keyboard"]);
    let mut overlaps = Vec::new();
    // 720 = kleinstes Fenster auf macOS (`style::MIN_WINDOW` dort).
    for w in (720u32..=1440).step_by(10) {
        let w = w as f32;
        rt.set_viewport((w, 800.0), 1.0);
        rt.frame(0.0);
        let transport = rect(&rt, "transport");
        let speed = rect(&rt, "speed");
        if transport[0] + transport[2] + 4.0 > speed[0] {
            overlaps.push((w, transport[0] + transport[2] + 4.0 - speed[0]));
        }
        let toggle = rect(&rt, "voices-toggle");
        assert!(
            toggle[0] + toggle[2] <= w,
            "Breite {w}: rechts abgeschnitten"
        );
        let device = rect(&rt, "device");
        assert!(
            device[2] >= style::SMALL_BTN - 0.5,
            "Breite {w}: Gerät {device:?}"
        );
    }
    assert!(
        overlaps.is_empty(),
        "Überlappung (Breite, pt): {overlaps:?}"
    );
}

/// Ohne Gerät: Warte-Schalter ausgegraut mit Tooltip, W wirkungslos, Gerät als „Kein
/// MIDI-Keyboard“. Mit Gerät: Name in der Leiste, W schaltet.
#[test]
fn wait_mode_needs_a_device() {
    let mut rt = runtime();
    let wait = element(&rt, "wait");
    assert!(wait.disabled, "ausgegraut ohne Gerät");
    assert!(rt.find("device").is_some());
    assert_eq!(
        element(&rt, "device-name").text.as_deref(),
        Some(crate::i18n::DE.menus.chip_no_input)
    );
    letter(&mut rt, "w");
    assert!(!rt.state.input.wait_on && !rt.state.wait_active());

    let _keyboard = plug(&mut rt, &[PIANO]);
    assert_eq!(element(&rt, "device-name").text.as_deref(), Some(PIANO));
    assert!(!element(&rt, "wait").disabled);
    letter(&mut rt, "w");
    assert!(rt.state.wait_active());
    assert!(rt.state.clock.wait_plan().is_some(), "Plan an der Uhr");
    click(&mut rt, "wait");
    assert!(!rt.state.wait_active());
    assert!(rt.state.clock.wait_plan().is_none());
}

/// Warte-Modus: Die Wiedergabe hält am ersten Haltepunkt der sichtbaren Stimmen, bis alle
/// seine Töne gedrückt sind (Reihenfolge egal), dann läuft sie weiter.
#[test]
fn the_song_waits_for_the_keyboard() {
    let mut rt = runtime();
    let mut keyboard = plug(&mut rt, &[PIANO]);
    rt.state.toggle_wait();
    let gate = first_gate(&rt);
    rt.state.toggle_play();
    for _ in 0..((gate.time + 1.0) * 60.0) as usize {
        rt.frame(1.0 / 60.0);
    }
    let held = rt.state.clock.position();
    assert!(
        held <= gate.time + 1e-6 && held > gate.time - 0.1,
        "hält bei {held}, Haltepunkt {}",
        gate.time
    );
    let keys: Vec<u8> = gate.keys.iter().collect();
    for &k in keys.iter().rev() {
        keyboard.down(k);
    }
    for _ in 0..30 {
        rt.frame(1.0 / 60.0);
    }
    assert!(
        rt.state.clock.position() > gate.time + 0.2,
        "läuft weiter: {}",
        rt.state.clock.position()
    );
    for &k in &keys {
        keyboard.up(k);
    }
}

/// Gedrückte Tasten: Kontur und Feedback über Live-Werte, ohne die View neu zu bauen.
/// Richtiger Ton grün, falscher rot.
#[test]
fn played_keys_show_up_without_rebuilding_the_view() {
    let mut rt = runtime();
    let mut keyboard = plug(&mut rt, &[PIANO]);
    rt.state.toggle_wait();
    let gate = first_gate(&rt);
    rt.state.toggle_play();
    for _ in 0..((gate.time + 0.5) * 60.0) as usize {
        rt.frame(1.0 / 60.0);
    }
    let builds = rt.state.view_builds.get();
    let right = gate.keys.iter().next().unwrap();
    let wrong = rt
        .state
        .timeline
        .range
        .iter()
        .find(|&k| {
            !practice::judge(
                &rt.state.timeline.onsets,
                gate.time,
                k,
                practice::window(1.0),
            )
        })
        .expect("eine Taste ohne Note");
    keyboard.down(right);
    rt.frame(1.0 / 60.0);
    let i = live_index(&rt, right);
    assert_eq!(rt.state.live.key_pressed[i].get(), 1.0);
    assert_eq!(
        rt.state.live.key_feedback_color[i].get(),
        style::rgb(style::FEEDBACK_OK)
    );
    assert!(element(&rt, &format!("pressed-{right}")).opacity > 0.99);
    // Feedback leuchtet auf und klingt nach FEEDBACK_HOLD wieder ab.
    let mut seen = Vec::new();
    for _ in 0..30 {
        seen.push(element(&rt, &format!("feedback-{right}")).opacity);
        rt.frame(1.0 / 60.0);
    }
    let peak = seen.iter().cloned().fold(0.0, f32::max);
    assert!(peak > 0.95, "{seen:?}");
    assert!(*seen.last().unwrap() < 0.3, "{seen:?}");

    keyboard.down(wrong);
    rt.frame(1.0 / 60.0);
    let j = live_index(&rt, wrong);
    assert_eq!(
        rt.state.live.key_feedback_color[j].get(),
        style::rgb(style::FEEDBACK_WRONG)
    );
    keyboard.up(wrong);
    keyboard.up(right);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.live.key_pressed[i].get(), 0.0);
    assert_eq!(rt.state.live.key_pressed[j].get(), 0.0);
    assert_eq!(rt.state.view_builds.get(), builds, "view ran");
}

/// Aufleuchten auf einer C-Taste: Die Beschriftung kommt mit auf die Feedback-Ebene, in
/// Weiß (rot) oder Dunkel (grün), und wechselt live, ohne die View neu zu bauen.
#[test]
fn key_labels_follow_the_feedback_color() {
    let mut rt = runtime();
    let mut keyboard = plug(&mut rt, &[PIANO]);
    let c = rt
        .state
        .timeline
        .range
        .iter()
        .find(|k| k % 12 == 0)
        .expect("ein C im Bereich");
    assert!(rt.find(&format!("feedback-label-{c}")).is_some());
    rt.state.toggle_play();
    rt.frame(1.0 / 60.0);
    let builds = rt.state.view_builds.get();
    let i = live_index(&rt, c);
    for _ in 0..2 {
        keyboard.down(c);
        rt.frame(1.0 / 60.0);
        keyboard.up(c);
        rt.frame(1.0 / 60.0);
        let fill = rt.state.live.key_feedback_color[i].get();
        let label = rt.state.live.key_feedback_label[i].get();
        let expected = if fill == style::rgb(style::FEEDBACK_OK) {
            style::label_on(style::FEEDBACK_OK)
        } else {
            assert_eq!(fill, style::rgb(style::FEEDBACK_WRONG));
            style::label_on(style::FEEDBACK_WRONG)
        };
        assert_eq!(label, style::rgb(expected));
    }
    // Ein C ohne Note um die Position: falsch, weiße Schrift auf Rot.
    let pos = rt.state.clock.position();
    let wrong = rt
        .state
        .timeline
        .range
        .iter()
        .filter(|k| k % 12 == 0)
        .find(|&k| !practice::judge(&rt.state.timeline.onsets, pos, k, practice::window(1.0)))
        .expect("ein falsches C");
    keyboard.down(wrong);
    rt.frame(1.0 / 60.0);
    let j = live_index(&rt, wrong);
    assert_eq!(
        rt.state.live.key_feedback_color[j].get(),
        style::rgb(style::FEEDBACK_WRONG)
    );
    assert_eq!(
        rt.state.live.key_feedback_label[j].get(),
        style::rgb(style::WHITE)
    );
    assert_eq!(rt.state.view_builds.get(), builds, "view ran");
}

/// Gerät weg, während der Warte-Modus wirkt und die Wiedergabe läuft: anhalten, Hinweis.
/// Wieder angesteckt: Hinweis weg, Warte-Modus wirkt wieder.
#[test]
fn losing_the_device_while_waiting_pauses_with_a_notice() {
    let mut rt = runtime();
    let mut keyboard = plug(&mut rt, &[PIANO]);
    rt.state.toggle_wait();
    rt.state.toggle_play();
    rt.frame(0.1);
    keyboard.down(60);
    rt.frame(0.0);
    unplug(&mut rt);
    assert!(!rt.state.clock.is_playing());
    assert_eq!(
        rt.state.input.notice.as_deref(),
        Some(crate::i18n::DE.sound.keyboard_lost)
    );
    assert!(rt.find("input-notice").is_some());
    assert!(element(&rt, "wait").disabled);
    assert!(rt.state.clock.wait_plan().is_none());
    assert!(
        rt.state.live.key_pressed.iter().all(|k| k.get() == 0.0),
        "gedrückte Tasten des alten Geräts sind los"
    );

    let _keyboard = plug(&mut rt, &[PIANO]);
    assert!(rt.find("input-notice").is_none());
    assert!(rt.state.wait_active(), "Warte-Modus bleibt eingeschaltet");

    // Ohne Warte-Modus: Gerät weg ändert nichts an der Wiedergabe.
    rt.state.toggle_wait();
    rt.state.toggle_play();
    unplug(&mut rt);
    assert!(rt.state.clock.is_playing());
    assert!(rt.state.input.notice.is_none());
}

/// Andere sichtbare Stimmen: neuer Plan an die Uhr.
#[test]
fn visibility_changes_renew_the_wait_plan() {
    let mut rt = runtime();
    let _keyboard = plug(&mut rt, &[PIANO]);
    rt.state.toggle_wait();
    let before = rt.state.clock.wait_plan().unwrap();
    let voice = rt.state.mix.iter().position(|m| !m.visible).unwrap();
    rt.state.toggle_visible(voice);
    let after = rt.state.clock.wait_plan().unwrap();
    assert!(!Arc::ptr_eq(&before, &after));
    assert_eq!(*after, rt.state.timeline.wait_plan());
}

/// Menü am Gerät: alle Eingänge, verbundener mit Haken; Wahl geht an den Watcher.
#[test]
fn the_device_menu_lists_inputs_and_chooses_one() {
    let mut rt = runtime();
    click(&mut rt, "device");
    let menu = rt.popup_menu().expect("Menü offen").clone();
    assert!(menu.find("none").is_some_and(|i| !i.is_enabled()));
    rt.resolve_popup(None).unwrap();

    let _keyboard = plug(&mut rt, &[PIANO, "Zweites Keyboard"]);
    click(&mut rt, "device");
    let menu = rt.popup_menu().expect("Menü offen").clone();
    assert!(menu.find("device:0").is_some_and(|i| i.is_checked()));
    assert!(menu.find("device:1").is_some_and(|i| !i.is_checked()));
    assert!(menu.find("play-own").is_some_and(|i| !i.is_checked()));
    rt.resolve_popup(Some("device:1")).unwrap();
    rt.frame(0.0);
    assert_eq!(
        rt.state.input.slot.take_choice_for_test(),
        Some(Some("Zweites Keyboard".into()))
    );
}

/// „Meine Töne über die App spielen“: global gespeichert, Standard aus.
#[test]
fn play_own_notes_is_saved_globally() {
    let dir = TempDir::new("play-own");
    let rt = runtime_with(&dir);
    assert!(!rt.state.input.play_own);
    let mut rt = rt;
    rt.update(|s, tx| ui::pick_device_menu(s, "play-own", tx));
    rt.frame(0.0);
    assert!(rt.state.input.play_own);
    rt.frame(1.1);
    assert!(saved_text(&dir).contains("\"play_own_notes\": true"));
    let rt = restart(rt, &dir);
    assert!(rt.state.input.play_own);
}

/// Töne vom Keyboard gehen an die Uhr; über die App klingen sie nur mit dem Schalter.
#[test]
fn own_notes_reach_the_clock_with_the_sound_switch() {
    let s = test_state();
    let clock = gain_clock();
    let sound = Arc::new(AtomicBool::new(false));
    let feed = InputFeed::new(Arc::new(|| {}));
    let mut side = InputSide::new(feed.clone(), sound.clone(), Default::default());
    let mut keyboard = input::FakeKeyboard::plug(&feed);
    keyboard.down(60);
    keyboard.send(&[0x90, 60, 0]); // Velocity 0 = Note Off
    side.drain(clock.as_ref(), &s.timeline, &s.live);
    sound.store(true, Ordering::Relaxed);
    keyboard.down(62);
    side.drain(clock.as_ref(), &s.timeline, &s.live);
    // Gerät neu verbunden: 62 gilt als losgelassen.
    let _other = input::FakeKeyboard::plug(&feed);
    side.drain(clock.as_ref(), &s.timeline, &s.live);
    assert_eq!(
        *clock.notes.lock().unwrap(),
        vec![
            (60, 100, false),
            (60, 0, false),
            (62, 100, true),
            (62, 0, true)
        ]
    );
}

/// Das Haltepedal des Keyboards geht mit dem Schalter an die Uhr; ein neu verbundenes Gerät
/// gilt als mit gelöstem Pedal (ein abgezogenes schickt kein „Pedal hoch“).
#[test]
fn keyboard_sustain_pedal_reaches_the_clock() {
    let s = test_state();
    let clock = gain_clock();
    let sound = Arc::new(AtomicBool::new(true));
    let feed = InputFeed::new(Arc::new(|| {}));
    let mut side = InputSide::new(feed.clone(), sound.clone(), Default::default());
    let mut keyboard = input::FakeKeyboard::plug(&feed);
    keyboard.send(&[0xb0, 64, 127, 0x90, 60, 80]);
    side.drain(clock.as_ref(), &s.timeline, &s.live);
    let _other = input::FakeKeyboard::plug(&feed);
    side.drain(clock.as_ref(), &s.timeline, &s.live);
    assert_eq!(*clock.sustain.lock().unwrap(), vec![(127, true), (0, true)]);
    assert_eq!(clock.notes.lock().unwrap()[0], (60, 80, true));
}

/// CoreMIDI lässt sich beim Start nicht initialisieren (kommt sporadisch vor): Der Watcher wird
/// nach 0,5 s, 2 s, 5 s und dann alle 10 s erneut gestartet, bis es klappt, und danach nicht
/// mehr. Fake: die ersten vier Versuche scheitern.
#[test]
fn watcher_start_is_retried_until_coremidi_works() {
    use crate::input::{InputFeed, StatusSlot};
    use crate::ports::{KeyboardWatcher, Wake};
    use std::sync::atomic::AtomicUsize;
    struct Failing(Arc<AtomicUsize>);
    impl KeyboardWatcher for Failing {
        fn spawn(&mut self, _: InputFeed, _: Arc<StatusSlot>, _: Wake) -> Result<(), String> {
            if self.0.fetch_add(1, Ordering::SeqCst) < 4 {
                Err("CoreMIDI: MIDI support could not be initialized (Fake)".into())
            } else {
                Ok(())
            }
        }
    }
    let mut rt = runtime();
    let calls = Arc::new(AtomicUsize::new(0));
    rt.state.input.starter = Box::new(Failing(calls.clone()));
    rt.update(|s, _| s.start_watcher());
    rt.frame(0.0);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    // In Schritten von 0,1 s: Zeitpunkt jedes weiteren Versuchs (relativ zum ersten `poll`).
    let mut at = Vec::new();
    let mut t = 0.0;
    while t < 60.0 {
        rt.frame(0.1);
        t += 0.1;
        let n = calls.load(Ordering::SeqCst);
        if n > at.len() + 1 {
            at.push((t * 10.0_f64).round() / 10.0);
        }
    }
    // Ein Frame (0,1 s) Spielraum: Die Frame-Zeiten summieren sich nicht exakt.
    let expected = [0.5, 2.5, 7.5, 17.5];
    assert_eq!(at.len(), expected.len(), "Versuche bei {at:?}");
    for (got, want) in at.iter().zip(expected) {
        assert!(
            (got - want).abs() <= 0.11,
            "Versuche bei {at:?}, erwartet {expected:?}"
        );
    }
    assert_eq!(calls.load(Ordering::SeqCst), 5);
    assert_eq!(rt.state.input.watcher, WatcherState::Running);
}
