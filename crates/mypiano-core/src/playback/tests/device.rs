use super::*;

/// Pause und Haltepunkt schicken nach dem Loslassen All Notes Off, der Loop-Umbruch vor der
/// Regler-Wiederherstellung ein `Chase` (Instrumente neu senden).
#[test]
fn pause_hold_and_wrap_signal_the_external_device() {
    let mut t = Transport::new(demo());
    let mut synth = FakeSynth::default();
    t.apply(Command::Play, &mut synth);
    render_seconds(&mut t, &mut synth, 0.5);
    assert!(synth.external.is_empty());
    t.apply(Command::Pause(0.5), &mut synth);
    assert_eq!(
        synth.external.last().map(|e| e.1),
        Some(MidiEvent::AllNotesOff)
    );

    let mut seq = loop_song();
    let _ = set_loop(&mut seq, span(1.0, 2.0));
    let mut all = Vec::new();
    seq.advance(1.5, &mut |e| all.push(e));
    seq.advance(1.0, &mut |e| all.push(e));
    let chase = all
        .iter()
        .position(|e| *e == MidiEvent::Chase)
        .expect("Chase");
    let restore = all
        .iter()
        .rposition(|e| *e == program(0, 0))
        .expect("Program bei A wiederhergestellt");
    assert!(chase < restore, "{all:?}");
    let last_off = all
        .iter()
        .rposition(|e| matches!(e, MidiEvent::NoteOff { .. }));
    assert!(
        last_off.is_some_and(|i| i < chase),
        "erst loslassen: {all:?}"
    );

    let mut t = Transport::new(Sequencer::new(&song(&[(60, 0.1, 0.5, 0, 0)], &[])));
    let mut synth = FakeSynth::default();
    t.set_wait_plan(plan(&[(0.1, 60)]));
    t.apply(Command::Play, &mut synth);
    render_seconds(&mut t, &mut synth, 0.3);
    assert!(t.is_holding());
    assert_eq!(
        synth
            .external
            .iter()
            .filter(|e| e.1 == MidiEvent::AllNotesOff)
            .count(),
        1
    );
}

/// CC7-Modus: Velocity bleibt, stumm = keine Noten, Lautstärke = CC7 des Songs × Gain, auch
/// nach Seek (Reset) und beim Umschalten.
#[test]
fn channel_volume_mode_scales_cc7_instead_of_velocity() {
    let s = song(
        &[
            (60, 0.0, 2.0, 0, 0),
            (64, 0.0, 2.0, 1, 1),
            (67, 1.0, 0.5, 0, 0),
        ],
        &[(
            0.0,
            0,
            ControlKind::Controller {
                controller: 7,
                value: 80,
            },
        )],
    );
    let mut seq = Sequencer::with_channel_volume(&s);
    let mut v = Vec::new();
    seq.set_voice_gain(0, 0.5, &mut |e| v.push(e));
    assert_eq!(v, [cc7(0, 50)], "Grundwert 100 × 0,5");
    let first = advance(&mut seq, 0.5);
    assert_eq!(first, [cc7(0, 40), on(0, 60, 100), on(1, 64, 100)]);
    // Stumm: klingende Note los, neue nicht; der Kanal bleibt beim Wert des Songs (eine
    // stumme Stimme zählt nicht, so bleibt z. B. der Klick auf Kanal 10 hörbar).
    let mut v = Vec::new();
    seq.set_voice_gain(1, 0.0, &mut |e| v.push(e));
    assert_eq!(v, [off(1, 64), cc7(1, 100)]);
    // Seek nach Reset: CC7 des Songs skaliert; Kanal 1 steht schon auf dem Grundwert.
    let after = seek(&mut seq, 1.2);
    assert_eq!(
        after,
        [MidiEvent::Reset, cc7(0, 40), on(0, 60, 100), on(0, 67, 100)]
    );
    let mut v = Vec::new();
    seq.set_voice_gain(1, 1.0, &mut |e| v.push(e));
    assert_eq!(v, [cc7(1, 100)], "wieder an: Grundwert");
    // Intern (ohne CC7-Modus) unverändert: Velocity skaliert, CC7 unberührt.
    let mut seq = Sequencer::new(&s);
    let mut v = Vec::new();
    seq.set_voice_gain(0, 0.5, &mut |e| v.push(e));
    assert!(v.is_empty());
    assert_eq!(advance(&mut seq, 0.5)[..2], [cc7(0, 80), on(0, 60, 50)]);
}

#[test]
fn loop_span_folds_linear_positions() {
    let l = span(1.0, 3.0).unwrap();
    assert_eq!(l.fold(0.5), 0.5, "vor dem Loop unverändert");
    assert_eq!(l.fold(2.5), 2.5);
    assert_eq!(l.fold(3.0), 1.0);
    assert_eq!(l.fold(3.5), 1.5);
    assert_eq!(l.fold(7.25), 1.25, "mehrere Durchläufe");
    assert_eq!(span(1.0, 1.01), None, "zu kurz");
    assert_eq!(span(1.0, f64::NAN), None);
}

/// An B: klingende Noten mit NoteOff los (kein Reset), Regler auf den Stand bei A, die
/// über A gehaltene Note neu anschlagen; die Note genau auf A kommt regulär.
#[test]
fn loop_wraps_cleanly_at_b() {
    let mut s = loop_song();
    assert_eq!(set_loop(&mut s, span(1.0, 2.0)), []);
    advance(&mut s, 1.75); // bis 1,75: C3, C4 (vorbei), E4 klingen, Pedal unten, Programm 5
    let events = advance(&mut s, 0.5); // über B = 2,0 bis 2,25 ≙ 1,25
    assert_eq!(
        events,
        [
            off(0, 48),
            off(0, 64),
            cc(0, 64, 0),  // Pedal hoch: vor A nie gesetzt → Grundwert
            program(0, 0), // Programm wie vor A
            on(0, 48, 100),
            on(0, 60, 100), // genau auf A
            cc(0, 64, 127), // 1,2: Pedal im zweiten Durchlauf
        ]
    );
    assert!(!events.contains(&MidiEvent::Reset));
    assert!((s.position() - 1.25).abs() < 1e-9);
    // Weiter wie im ersten Durchlauf: C4 aus, E4, Programm.
    assert_eq!(
        advance(&mut s, 0.5),
        [off(0, 60), on(0, 64, 100), program(0, 5)]
    );
}

#[test]
fn many_small_steps_wrap_like_one_big_step() {
    let mut big = loop_song();
    let mut small = loop_song();
    set_loop(&mut big, span(1.0, 2.0));
    set_loop(&mut small, span(1.0, 2.0));
    let all = advance(&mut big, 5.5);
    let mut pieces = Vec::new();
    for _ in 0..5500 {
        pieces.extend(advance(&mut small, 0.001));
    }
    assert_eq!(pieces, all);
    assert!((big.position() - 1.5).abs() < 1e-9, "{}", big.position());
    assert!(
        (small.position() - 1.5).abs() < 1e-6,
        "{}",
        small.position()
    );
    let wraps = all.iter().filter(|e| **e == off(0, 48)).count();
    assert_eq!(wraps, 4, "1→2 viermal umgebrochen");
}

/// Ein Schritt, der genau auf B endet, bricht erst am Anfang des nächsten um (dann, wenn
/// das Sample bei B gerendert wird). Die Position gilt aber schon als A.
#[test]
fn a_step_ending_exactly_on_b_wraps_with_the_next_step() {
    let mut s = loop_song();
    set_loop(&mut s, span(1.0, 2.0));
    advance(&mut s, 1.0);
    let at_b = advance(&mut s, 1.0);
    assert!(!at_b.contains(&off(0, 48)), "{at_b:?}");
    assert_eq!(s.position(), 1.0);
    let next = advance(&mut s, 0.01);
    assert_eq!(next[0], off(0, 48));
    assert!(next.contains(&on(0, 60, 100)));
}

/// RPN/Data Entry bleiben unberührt: Data Entry 0 bei gewähltem RPN 0 stellte sonst den
/// Pitch-Bend-Bereich auf 0.
#[test]
fn parameter_controllers_are_not_restored() {
    let kind = |controller, value| ControlKind::Controller { controller, value };
    let mut s = Sequencer::new(&song(
        &[(60, 0.0, 0.1, 0, 0)],
        &[
            (1.1, 0, kind(101, 0)),
            (1.1, 0, kind(100, 0)),
            (1.1, 0, kind(6, 12)),
            (1.2, 0, kind(7, 80)),
            (1.3, 0, ControlKind::PitchBend(9000)),
        ],
    ));
    set_loop(&mut s, span(1.0, 2.0));
    advance(&mut s, 1.5);
    let events = advance(&mut s, 0.6);
    let restored: Vec<_> = events
        .iter()
        .take_while(|e| !matches!(e, MidiEvent::NoteOn { .. }))
        .copied()
        .collect();
    assert_eq!(
        &restored[..2],
        [
            cc(0, 7, 100),
            MidiEvent::Control {
                channel: 0,
                kind: ControlKind::PitchBend(8192)
            }
        ]
    );
}

/// Hinter B gesprungen: kein Loop, normal weiter. Wieder davor: Loop greift.
#[test]
fn loop_engages_only_before_b() {
    let mut s = loop_song();
    set_loop(&mut s, span(1.0, 2.0));
    seek(&mut s, 2.2);
    assert_eq!(s.engaged_loop(), None);
    advance(&mut s, 1.0);
    assert!((s.position() - 3.2).abs() < 1e-9);
    seek(&mut s, 0.5);
    assert!(
        s.engaged_loop().is_some(),
        "vor A: läuft in den Loop hinein"
    );
    advance(&mut s, 2.0);
    assert!((s.position() - 1.5).abs() < 1e-9);
    set_loop(&mut s, None);
    advance(&mut s, 1.0);
    assert!((s.position() - 2.5).abs() < 1e-9);
}

#[test]
fn changing_the_loop_on_b_wraps_first() {
    let mut s = loop_song();
    set_loop(&mut s, span(1.0, 2.0));
    advance(&mut s, 2.0); // steht genau auf B, Umbruch steht aus
    let events = set_loop(&mut s, span(0.5, 3.0));
    assert_eq!(events[0], off(0, 48), "{events:?}");
    assert_eq!(s.position(), 1.0);
    assert_eq!(s.engaged_loop(), span(0.5, 3.0));
}

/// Bei 25 % dauert der Loop 0,5–1,0 s im Song 2 s Audio. Der Umbruch fällt genau auf das
/// Sample, an dem B erreicht ist (4 s, 6 s, 8 s), nicht auf den Anfang eines 64er-Blocks.
#[test]
fn loop_wrap_is_sample_exact_at_25_percent() {
    let (mut t, mut synth) = loop_transport(0.25, span(0.5, 1.0));
    render_seconds(&mut t, &mut synth, 9.0);
    let restarts: Vec<usize> = synth
        .log
        .iter()
        .filter(|(_, e)| *e == on(0, 60, 100))
        .map(|&(at, _)| at)
        .collect();
    // Erster Anschlag regulär am Anfang seines 64er-Blocks (2 s = 96 000 liegt im Block ab
    // 95 936), danach genau auf B.
    assert_eq!(restarts, [95_936, 192_000, 288_000, 384_000]);
    let held: Vec<usize> = synth
        .log
        .iter()
        .filter(|(_, e)| *e == on(0, 48, 100))
        .map(|&(at, _)| at)
        .collect();
    assert_eq!(held, [0, 192_000, 288_000, 384_000], "C3 neu bei A");
    // Linear zählt weiter, gefaltet ist es die Sequencer-Position.
    assert!((t.linear() - 2.25).abs() < 1e-9, "{}", t.linear());
    let folded = t.engaged_loop().unwrap().fold(t.linear());
    assert!((folded - t.position()).abs() < 1e-9);
    assert!((t.position() - 0.75).abs() < 1e-9, "{}", t.position());
}

/// Der Umbruch kommt auch ohne Zweierpotenzen auf das Sample genau (Gleitkomma-Rest).
#[test]
fn loop_wrap_is_sample_exact_with_odd_numbers() {
    let (mut t, mut synth) = loop_transport(0.7, span(0.5, 0.9137));
    render_seconds(&mut t, &mut synth, 3.0);
    let len_samples = (0.9137 - 0.5) / 0.7 * SR;
    let first_b = 0.9137 / 0.7 * SR;
    let restarts: Vec<f64> = synth
        .log
        .iter()
        .filter(|(_, e)| *e == on(0, 48, 100))
        .skip(1)
        .map(|&(at, _)| at as f64)
        .collect();
    assert!(restarts.len() >= 3, "{restarts:?}");
    for (k, &at) in restarts.iter().enumerate() {
        let exact = first_b + k as f64 * len_samples;
        assert!(
            (at - exact.ceil()).abs() <= 1.0,
            "Umbruch {k}: {at} statt {exact}"
        );
    }
}

#[test]
fn set_loop_rebases_linear_and_floor() {
    let (mut t, mut synth) = loop_transport(1.0, span(0.5, 1.0));
    render_seconds(&mut t, &mut synth, 1.75); // 0 → 1,0 → 0,5 → 1,0 → 0,5…: bei 0,75
    assert!((t.linear() - 1.75).abs() < 1e-9);
    assert_eq!(t.floor(), 0.0);
    t.apply(
        Command::SetLoop {
            span: None,
            shown: 0.75,
        },
        &mut synth,
    );
    assert!((t.linear() - 0.75).abs() < 1e-9);
    assert!((t.floor() + 1.0).abs() < 1e-9, "um dieselbe Differenz");
    assert_eq!(t.engaged_loop(), None);
}
