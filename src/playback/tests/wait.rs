use super::*;

/// Vor dem Haltepunkt hält alles: Melodie und Begleitung schlagen nichts an, klingende
/// Noten werden losgelassen, die Position steht genau am Haltepunkt.
#[test]
fn wait_holds_before_the_gate_until_its_keys_are_pressed() {
    let mut t = melody_and_accompaniment();
    let mut synth = FakeSynth::default();
    t.set_wait_plan(plan(&[(0.5, 60), (1.0, 64)]));
    t.apply(Command::Play, &mut synth);
    render_seconds(&mut t, &mut synth, 1.0);
    assert_eq!(t.position(), 0.5, "steht genau am Haltepunkt");
    assert!(t.is_holding());
    assert_eq!(
        events_since(&synth, 0)
            .into_iter()
            .filter(|e| !matches!(e, MidiEvent::Reset))
            .collect::<Vec<_>>(),
        [on(1, 55, 100), off(1, 55)],
        "G3 klang und ist losgelassen, C4 und C3 kamen nicht"
    );
    assert_eq!(synth.rendered, 48_000, "der Ausklang wird weiter gerendert");

    // Falscher Ton: weiter warten.
    press(&mut t, &mut synth, 62);
    let mark = synth.log.len();
    render_seconds(&mut t, &mut synth, 0.5);
    assert_eq!(t.position(), 0.5);
    assert!(events_since(&synth, mark).is_empty());

    // Richtiger Ton: G3 neu, dann C4 am Haltepunkt, dann C3 bei 0,75.
    press(&mut t, &mut synth, 60);
    let mark = synth.log.len();
    render_seconds(&mut t, &mut synth, 0.3);
    assert!(!t.is_holding());
    assert!((t.position() - 0.8).abs() < 1e-9, "{}", t.position());
    assert_eq!(
        events_since(&synth, mark),
        [on(1, 55, 100), on(0, 60, 100), on(1, 48, 100)]
    );
    // Und vor E4 bei 1,0 wieder halten.
    render_seconds(&mut t, &mut synth, 1.0);
    assert_eq!(t.position(), 1.0);
    assert!(t.is_holding());
}

#[test]
fn a_chord_waits_for_every_key_in_any_order() {
    let mut t = Transport::new(Sequencer::new(&song(
        &[
            (60, 0.5, 1.0, 0, 0),
            (64, 0.52, 1.0, 0, 0),
            (67, 0.54, 1.0, 0, 0),
        ],
        &[],
    )));
    let mut synth = FakeSynth::default();
    t.set_wait_plan(plan(&[(0.5, 60), (0.52, 64), (0.54, 67)]));
    t.apply(Command::Play, &mut synth);
    render_seconds(&mut t, &mut synth, 1.0);
    assert_eq!(t.position(), 0.5);
    for key in [67, 61, 60, 59] {
        press(&mut t, &mut synth, key);
        render_seconds(&mut t, &mut synth, 0.1);
        assert_eq!(t.position(), 0.5, "nach {key}: E fehlt noch");
    }
    press(&mut t, &mut synth, 64);
    render_seconds(&mut t, &mut synth, 0.1);
    assert!((t.position() - 0.6).abs() < 1e-9, "{}", t.position());
    let keys: Vec<u8> = note_on_times(&synth).iter().map(|&(_, k)| k).collect();
    assert_eq!(
        keys,
        [60, 64, 67],
        "der ganze Akkord, gestaffelt wie im Song"
    );
}

/// Wer pünktlich (knapp vor dem Haltepunkt) spielt, merkt den Warte-Modus nicht.
#[test]
fn keys_pressed_in_time_never_stop_playback() {
    let mut t = melody_and_accompaniment();
    let mut synth = FakeSynth::default();
    t.set_wait_plan(plan(&[(0.5, 60), (1.0, 64)]));
    t.apply(Command::Play, &mut synth);
    render_seconds(&mut t, &mut synth, 0.3);
    press(&mut t, &mut synth, 60); // 0,2 s vor dem Haltepunkt
    for _ in 0..60 {
        render_seconds(&mut t, &mut synth, 0.01);
        assert!(!t.is_holding(), "bei {}", t.position());
    }
    assert!((t.position() - 0.9).abs() < 1e-9);
    press(&mut t, &mut synth, 64); // 0,1 s davor
    render_seconds(&mut t, &mut synth, 0.5);
    assert!((t.position() - 1.4).abs() < 1e-9);
    // Zu früh (0,3 s) zählt nicht.
    let mut t = melody_and_accompaniment();
    t.set_wait_plan(plan(&[(0.5, 60)]));
    t.apply(Command::Play, &mut synth);
    render_seconds(&mut t, &mut synth, 0.2);
    press(&mut t, &mut synth, 60);
    render_seconds(&mut t, &mut synth, 1.0);
    assert_eq!(t.position(), 0.5);
}

/// Ein Haltepunkt genau am Start: Play hält sofort.
#[test]
fn a_gate_at_the_start_holds_right_away() {
    let mut t = Transport::new(Sequencer::new(&song(&[(60, 0.0, 1.0, 0, 0)], &[])));
    let mut synth = FakeSynth::default();
    t.set_wait_plan(plan(&[(0.0, 60)]));
    t.apply(Command::Play, &mut synth);
    render_seconds(&mut t, &mut synth, 0.5);
    assert_eq!(t.position(), 0.0);
    assert!(note_on_times(&synth).is_empty());
    press(&mut t, &mut synth, 60);
    render_seconds(&mut t, &mut synth, 0.5);
    assert_eq!(
        note_on_times(&synth),
        [(0.5, 60)],
        "Ton beim ersten Sample danach"
    );
}

#[test]
fn turning_wait_off_or_seeking_while_holding() {
    let mut t = melody_and_accompaniment();
    let mut synth = FakeSynth::default();
    t.set_wait_plan(plan(&[(0.5, 60), (1.0, 64)]));
    t.apply(Command::Play, &mut synth);
    render_seconds(&mut t, &mut synth, 1.0);
    // Seek zurück: hält wieder bei 0,5, auch wenn 60 vorher angeschlagen war.
    press(&mut t, &mut synth, 60);
    t.apply(Command::Seek(0.25), &mut synth);
    render_seconds(&mut t, &mut synth, 1.0);
    assert_eq!(t.position(), 0.5, "Seek vergisst den Anschlag");
    // Aus: läuft weiter (G3 neu angeschlagen).
    let old = t.set_wait_plan(None);
    assert!(old.is_some());
    let mark = synth.log.len();
    render_seconds(&mut t, &mut synth, 0.5);
    assert!((t.position() - 1.0).abs() < 1e-9);
    assert_eq!(
        events_since(&synth, mark)[..2],
        [on(1, 55, 100), on(0, 60, 100)]
    );
    // Pause am Haltepunkt und wieder Play: hält weiter.
    t.set_wait_plan(plan(&[(1.5, 67)]));
    render_seconds(&mut t, &mut synth, 1.0);
    assert_eq!(t.position(), 1.5);
    t.apply(Command::Pause(1.5), &mut synth);
    t.apply(Command::Play, &mut synth);
    render_seconds(&mut t, &mut synth, 0.2);
    assert_eq!(t.position(), 1.5);
}

/// Loop A–B mit Haltepunkten bei A und mitten drin: In jedem Durchlauf neu anschlagen.
#[test]
fn wait_mode_inside_a_loop_waits_again_on_every_pass() {
    let mut t = melody_and_accompaniment();
    let mut synth = FakeSynth::default();
    t.set_wait_plan(plan(&[(0.5, 60), (1.0, 64)]));
    let span = LoopSpan::new(0.5, 1.5);
    t.apply(Command::SetLoop { span, shown: 0.0 }, &mut synth);
    t.apply(Command::Play, &mut synth);
    render_seconds(&mut t, &mut synth, 1.0);
    assert_eq!(t.position(), 0.5);
    press(&mut t, &mut synth, 60);
    render_seconds(&mut t, &mut synth, 1.0);
    assert_eq!(t.position(), 1.0);
    press(&mut t, &mut synth, 64);
    render_seconds(&mut t, &mut synth, 0.25);
    assert!((t.position() - 1.25).abs() < 1e-9);
    // Grenze für die Anzeige über den Umbruch: bis B (0,25 s), dann 0 bis zum Haltepunkt A.
    assert!((t.until_linear() - (t.linear() + 0.25)).abs() < 1e-9);
    let ons_before = note_on_times(&synth).len();
    render_seconds(&mut t, &mut synth, 1.0);
    assert_eq!(t.position(), 0.5, "nach dem Umbruch wartet A wieder");
    assert!(t.is_holding());
    assert_eq!(
        note_on_times(&synth).len(),
        ons_before + 1,
        "nur G3 bei A neu angeschlagen, C4 nicht"
    );
    assert_eq!(note_on_times(&synth).last().unwrap().1, 55);
    assert!((t.until_linear() - t.linear()).abs() < 1e-12);
    press(&mut t, &mut synth, 60);
    render_seconds(&mut t, &mut synth, 0.25);
    assert!((t.position() - 0.75).abs() < 1e-9);
}

/// Der Haltepunkt liegt bei jedem Tempo an derselben Song-Stelle; das Fenster für frühe
/// Anschläge ist in Echtzeit gleich (in Song-Zeit also kürzer).
#[test]
fn wait_mode_at_half_speed() {
    let mut t = melody_and_accompaniment();
    let mut synth = FakeSynth::default();
    t.set_wait_plan(plan(&[(0.5, 60), (1.0, 64)]));
    t.apply(Command::SetSpeed(0.5), &mut synth);
    t.apply(Command::Play, &mut synth);
    render_seconds(&mut t, &mut synth, 0.7); // Song 0,35: 0,3 s Echtzeit vor dem Haltepunkt
    press(&mut t, &mut synth, 60);
    render_seconds(&mut t, &mut synth, 1.0);
    assert_eq!(t.position(), 0.5, "0,3 s Echtzeit zu früh zählt nicht");
    press(&mut t, &mut synth, 60);
    render_seconds(&mut t, &mut synth, 0.8); // Song 0,9: 0,2 s Echtzeit vor E4
    press(&mut t, &mut synth, 64);
    render_seconds(&mut t, &mut synth, 0.4);
    assert!((t.position() - 1.1).abs() < 1e-9, "{}", t.position());
}

#[test]
fn note_input_does_not_change_anything_without_a_plan() {
    let mut t = melody_and_accompaniment();
    let mut synth = FakeSynth::default();
    t.apply(Command::Play, &mut synth);
    press(&mut t, &mut synth, 60);
    render_seconds(&mut t, &mut synth, 1.0);
    assert!((t.position() - 1.0).abs() < 1e-9);
    assert_eq!(t.until_linear(), f64::INFINITY);
}
