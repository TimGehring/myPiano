use super::*;

#[test]
fn advance_emits_events_in_order_within_the_window() {
    let mut s = demo();
    assert_eq!(
        advance(&mut s, 0.5),
        [program(0, 0), program(1, 48), on(0, 60, 100)]
    );
    assert_eq!(advance(&mut s, 0.5), []); // [0,5; 1,0): nichts, 1,0 gehört zum nächsten Fenster
    // Zweierpotenz-Schritte, damit die Summen exakt sind.
    assert_eq!(
        advance(&mut s, 0.125),
        [on(1, 64, 100), on(9, 38, 100), off(9, 38)]
    );
    assert_eq!(advance(&mut s, 0.375), [program(1, 40)]); // E4 endet bei 1,5 = Fensterende
    assert_eq!(advance(&mut s, 0.25), [off(1, 64)]);
    assert_eq!(advance(&mut s, 10.0), [off(0, 60)]);
    assert_eq!(advance(&mut s, 1.0), []);
    assert!((s.position() - 12.75).abs() < 1e-9);
}

#[test]
fn drums_stay_on_channel_ten() {
    let mut s = demo();
    let events = advance(&mut s, 1.05);
    assert!(events.contains(&on(9, 38, 100)), "{events:?}");
}

#[test]
fn small_steps_emit_every_event_exactly_once() {
    let mut big = demo();
    let mut small = demo();
    let all = advance(&mut big, 3.0);
    let mut pieces = Vec::new();
    for _ in 0..3000 {
        pieces.extend(advance(&mut small, 0.001));
    }
    assert_eq!(pieces, all);
}

#[test]
fn note_off_comes_before_a_restrike_of_the_same_key() {
    let mut s = Sequencer::new(&song(&[(60, 0.0, 1.0, 0, 0), (60, 1.0, 1.0, 0, 0)], &[]));
    advance(&mut s, 0.5);
    assert_eq!(advance(&mut s, 1.0), [off(0, 60), on(0, 60, 100)]);
}

#[test]
fn seek_into_held_notes_restrikes_them_and_restores_instruments() {
    let mut s = demo();
    advance(&mut s, 0.2);
    // Bei 1,3 s klingen C4 (seit 0) und E4 (seit 1,0); die Snare ist schon vorbei.
    // Kanal 1 hat inzwischen Programm 40 (nur der letzte Wert, nicht erst 48).
    assert_eq!(
        seek(&mut s, 1.3),
        [
            MidiEvent::Reset,
            program(0, 0),
            program(1, 40),
            on(0, 60, 100),
            on(1, 64, 100),
        ]
    );
    // Die neu angeschlagenen Noten enden regulär, die Snare kommt nicht nochmal.
    assert_eq!(advance(&mut s, 0.3), [off(1, 64)]);
    assert_eq!(advance(&mut s, 0.5), [off(0, 60)]);
}

#[test]
fn seek_backwards_replays_and_never_sends_stray_note_offs() {
    let mut s = demo();
    advance(&mut s, 3.0);
    assert_eq!(seek(&mut s, 0.0), [MidiEvent::Reset]);
    // Was genau an der Seek-Position beginnt, kommt mit dem nächsten advance.
    assert_eq!(
        advance(&mut s, 0.1),
        [program(0, 0), program(1, 48), on(0, 60, 100)]
    );
    // Seek an eine Stelle, an der nichts klingt: danach keine NoteOffs für alte Noten.
    seek(&mut s, 5.0);
    assert_eq!(advance(&mut s, 1.0), []);
}

#[test]
fn seek_exactly_to_a_note_end_does_not_restrike_it() {
    let mut s = demo();
    let events = seek(&mut s, 1.5); // E4 endet genau hier
    assert!(!events.contains(&on(1, 64, 100)), "{events:?}");
    assert!(events.contains(&on(0, 60, 100)));
}

#[test]
fn long_notes_far_before_the_seek_position_are_found() {
    let mut notes = vec![(36, 0.0, 30.0, 0, 0)];
    notes.extend((0..200).map(|i| (72, 0.1 * f64::from(i), 0.05, 0, 0)));
    let mut s = Sequencer::new(&song(&notes, &[]));
    assert_eq!(seek(&mut s, 25.0), [MidiEvent::Reset, on(0, 36, 100)]);
}

#[test]
fn voice_gain_scales_velocity_and_mutes() {
    let mut s = demo();
    let mut out = Vec::new();
    s.set_voice_gain(1, 0.5, &mut |e| out.push(e));
    assert!(out.is_empty());
    let events = advance(&mut s, 1.05);
    assert!(events.contains(&on(1, 64, 50)), "{events:?}");
    assert!(events.contains(&on(0, 60, 100)));
    // Stumm schalten: klingende Noten der Spur (E4, Snare) gehen aus, C4 nicht.
    s.set_voice_gain(1, 0.0, &mut |e| out.push(e));
    assert_eq!(out, [off(1, 64), off(9, 38)]);
    // Kein doppeltes NoteOff am regulären Ende, keine neuen Noten der Spur.
    assert_eq!(advance(&mut s, 0.5), [program(1, 40)]);
    assert_eq!(
        seek(&mut s, 1.05),
        [
            MidiEvent::Reset,
            program(0, 0),
            program(1, 48),
            on(0, 60, 100)
        ]
    );
    assert_eq!(s.voice_gain(1), Some(0.0));
    assert_eq!(s.voice_gain(7), None);
}

#[test]
fn quiet_gain_never_turns_a_note_into_a_note_off() {
    let mut s = Sequencer::new(&song(&[(60, 0.0, 1.0, 0, 0)], &[]));
    s.set_voice_gain(0, 0.001, &mut |_| {});
    assert_eq!(advance(&mut s, 0.1), [on(0, 60, 1)]);
}

#[test]
fn clock_folds_at_the_loop_end() {
    let c = VirtualClock::new();
    c.set_loop(span(1.0, 2.0));
    c.play();
    c.set_time(1.5);
    assert_eq!(c.position(), 1.5);
    assert!(c.is_looping());
    c.set_time(2.0);
    assert_eq!(c.position(), 1.0);
    c.set_time(4.75);
    assert_eq!(c.position(), 1.75);
    c.set_speed(0.25); // Neuer Anker an der gefalteten Position, Loop bleibt.
    c.set_time(5.75);
    assert_eq!(c.position(), 1.0);
    c.seek(2.5);
    assert!(!c.is_looping(), "hinter B: kein Loop");
    c.set_time(9.75);
    assert_eq!(c.position(), 3.5);
    c.seek(0.0);
    assert!(c.is_looping());
    c.set_loop(None);
    assert!(!c.is_looping());
    assert_eq!(c.loop_span(), None);
}

#[test]
fn switch_clock_hands_over_the_loop() {
    let first = std::sync::Arc::new(VirtualClock::new());
    let second = std::sync::Arc::new(VirtualClock::new());
    let clock = SwitchClock::new(first.clone());
    clock.set_loop(span(1.0, 2.0));
    clock.play();
    first.set_time(2.5);
    assert_eq!(clock.position(), 1.5);
    clock.switch_to(second.clone());
    assert_eq!(second.loop_span(), span(1.0, 2.0));
    second.set_time(0.75);
    assert_eq!(clock.position(), 1.25, "weiter im Loop");
}

#[test]
fn speed_is_sanitized() {
    let mut t = Transport::new(demo());
    let mut synth = FakeSynth::default();
    t.apply(Command::SetSpeed(f64::NAN), &mut synth);
    assert_eq!(t.speed(), 1.0);
    t.apply(Command::SetSpeed(0.0), &mut synth);
    assert_eq!(t.speed(), 0.05);
}
