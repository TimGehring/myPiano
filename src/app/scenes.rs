//! Headless-Startzustände (`--snap … --scene NAME`).

use super::*;

/// Name und Startzustand einer Scene.
pub type Scene = (&'static str, fn(&mut State));

/// Benannte Startzustände für `--snap … --scene NAME`.
pub const SCENES: &[Scene] = &[
    ("later", |s| s.seek(2.0)),
    // test.mid: mitten in C-Dur, Am als Nächstes (mit `--song` ein anderer Song bei 17 s).
    ("chords", |s| s.seek(17.0)),
    // Wie ohne SoundFont (headless gibt es nie Audio, nur der Hinweis ist zu sehen).
    ("no-audio", |s| {
        let t = s.texts();
        s.audio_notice = Some((t.sound.no_sound)(&(t.sound.no_font_in)(
            t.platform.soundfont_dir,
        )));
        s.seek(2.0)
    }),
    ("playing", |s| s.toggle_play()),
    // Übemodus „Rechte Hand“ (mit `--song` einer Datei mit Klavier, z. B. „bohemian rhapsody
    // piano solo.mid“): linke Hand blass, Position 20 s.
    ("hands", |s| {
        s.set_hand_mode(hands::HandMode::Right);
        s.seek(20.0)
    }),
    // Loop über Takt 3–4 von test.mid (bei 120 BPM 4/4: 4–8 s), Position darin.
    ("loop", |s| {
        s.seek(5.0);
        let span = s.bars.span_around(4.0, 7.9);
        s.set_loop(span, true);
    }),
    // Review-Stand Schritt 7 (mit `--song "assets/midi/Queen - Bohemian Rhapsody.mid"`):
    // 1:41, Loop über die Takte um die Position an.
    ("review", |s| {
        s.seek(101.0);
        let span = s.bars.span_around(99.0, 104.0);
        s.set_loop(span, true);
    }),
    ("slow", |s| {
        s.set_speed_pct(50.0);
        s.toggle_play()
    }),
    // Startbildschirm mit Beispielen (einer davon nicht gefunden), headless ohne
    // Bibliothek.
    ("start", |s| s.show_sample_start_screen()),
    // MIDI-Keyboard (Fake) angesteckt, Warte-Modus an: hält am nächsten Haltepunkt nach
    // 2 s, dessen Töne und ein falscher gedrückt.
    ("keyboard", |s| s.show_sample_keyboard()),
    // Sync-Test mit (vorgetäuschtem) MIDI-Ausgang und 23 ms Latenz-Ausgleich.
    ("sync", |s| {
        s.sync_test = true;
        s.output = Some("Sound Module".into());
        s.fonts.set_latency("Sound Module", 23.0);
    }),
    // Schritt 14: Erster Start bei leerer Bibliothek (headless ist sie immer leer).
    ("welcome", |s| s.show_sample_welcome()),
    // Übemodus „Rechte Hand“ mit offener Info-Box (mit `--song` einer Datei mit Klavier).
    ("info", |s| {
        s.set_hand_mode(hands::HandMode::Right);
        s.info = Some(InfoTopic::Practice);
        s.seek(20.0)
    }),
    ("shortcuts", |s| {
        s.seek(2.0);
        s.shortcuts_open = true;
    }),
    // Chip-Zustände: Eingang erkannt, noch keine Taste; Klangquelle lädt; Ausgang getrennt.
    ("chip-presskey", |s| {
        s.show_sample_devices(&["Digital Piano"], &[]);
        s.seek(2.0)
    }),
    ("chip-loading", |s| {
        s.fonts.loading = Some("FluidR3_GM.sf2".into());
        s.fonts.load_kind = sound::LoadKind::Switch;
        s.seek(2.0)
    }),
    ("chip-lost", |s| {
        s.show_sample_devices(&[], &[]);
        s.lost_output = Some("Sound Module".into());
        s.output_notice = Some((s.texts().sound.output_lost)("Sound Module"));
        s.seek(2.0)
    }),
    // Schritt 15: Übe-Hilfen. Vorzähler 1 Takt am Song-Anfang, Position am Beginn des Vorlaufs
    // (negative Zeit).
    ("count-in", |s| {
        s.set_count_in_bars(1);
        s.seek(0.0);
        s.toggle_play();
    }),
    // Loop Takt 1–2, Vorzähler vor jedem Durchlauf, Tempo steigern an und schon gestiegen.
    ("aids", |s| {
        s.seek(1.0);
        let span = s.bars.span_around(0.0, 3.9);
        s.set_loop(span, true);
        s.set_count_in_bars(1);
        s.set_count_in_each_pass(true);
        s.toggle_ramp();
        s.aids.ramp.pass_done(None);
        s.aids.ramp.pass_done(None);
        let pct = s.aids.ramp.current_pct();
        s.apply_speed(pct);
    }),
    // Tempo steigern ohne Loop: ausgegraut, Tooltip offen.
    ("aids-noloop", |s| {
        s.seek(2.0);
        s.set_count_in_bars(1);
        s.hint.hovered = Some("ramp".into());
        s.hint.shown = true;
    }),
    // Schritt 16: Lautstärke pro Stimme (schmal: Regler nur in der Zeile unter der Maus) und
    // Akkord-Markierungen; mit `--song` einer Datei mit Klavier und `--size 960x640`.
    ("volume-hover", |s| {
        s.set_hand_mode(hands::HandMode::Right);
        s.sidebar_choice.set(Some(SidebarChoice {
            open: true,
            narrow: true,
        }));
        s.voice_hover = Some(1);
        s.seek(7.0)
    }),
    // Rechte Hand bei 7 s: drei Akkordwechsel in der Roll (B/D, C#dim7, F7/C im Piano-Solo).
    ("marks", |s| {
        s.set_hand_mode(hands::HandMode::Right);
        s.seek(7.0)
    }),
    // Akkord-Markierungen aus (zum Vergleich).
    ("no-marks", |s| {
        s.show_chord_marks = false;
        s.seek(7.0)
    }),
    // Dynamik und Pedal (mit `--song assets/midi/test-dynamics.mid`): Crescendo in Takt 2–4,
    // Nachtreten an jedem Taktstrich; Streicher flach.
    ("dynamics", |s| s.seek(4.0)),
    // Dasselbe mit beiden Schaltern aus (zum Vergleich).
    ("dynamics-off", |s| {
        s.set_show_dynamics(false);
        s.set_show_pedal(false);
        s.seek(4.0)
    }),
    // pp mit langem Pedal, schnellem Nachtreten (bei 28 s) und Halbpedal (ab 31 s).
    ("dynamics-late", |s| s.seek(26.0)),
    // Tooltip über der Sanduhr (kein Keyboard): Wartezeit schon um.
    ("hint", |s| {
        s.seek(2.0);
        s.hint.hovered = Some("wait".into());
        s.hint.shown = true;
    }),
    // Schritt 18 (mit `--song "assets/midi/Queen - Bohemian Rhapsody.mid"`): Rock-Teil mit
    // eigenem Trennpunkt G3 im Loop (Rechte Hand), eine Note von Hand umgesetzt, Pause bei 3:50.
    ("hand-section", |s| {
        s.seek(230.0);
        let span = s.bars.span_around(210.0, 270.0);
        s.set_loop(span, true);
        s.set_hand_mode(hands::HandMode::Right);
        s.set_hand_split(Some(55));
        if let Some(i) = s
            .notes
            .iter()
            .position(|n| n.look.hand.is_some() && n.start > 230.4 && n.duration > 0.15)
        {
            s.toggle_note_hand(i);
        }
    }),
    // Schritt 20 Teil 2: iPad-Oberfläche (Touch, sicherer Bereich wie iPad quer), Loop Takt 3–4
    // wie `loop`; mit `--size 1194x834` (quer) oder `--size 834x1194` (hoch).
    ("ipad", |s| s.show_sample_ipad()),
    // Panel „Stimmen & Üben“ offen, Lautstärke der ersten Stimme aufgeklappt.
    ("ipad-panel", |s| {
        s.show_sample_ipad();
        s.tap.panel_open = true;
        s.tap.volume_open = Some(0);
    }),
    // Tempo-Popover offen.
    ("ipad-tempo", |s| {
        s.show_sample_ipad();
        s.set_speed_pct(75.0);
        s.tap.tempo_open = true;
    }),
    // Startbildschirm auf dem iPad.
    ("ipad-start", |s| {
        s.show_sample_start_screen();
        s.touch = true;
        s.tap.preview_safe_area = Some(IPAD_SAFE_AREA);
    }),
    // Erster Start auf dem iPad.
    ("ipad-welcome", |s| {
        s.show_sample_welcome();
        s.touch = true;
        s.tap.preview_safe_area = Some(IPAD_SAFE_AREA);
    }),
];

/// Sicherer Bereich des iPad quer (Statusleiste oben, Home-Balken unten), für die Scenes.
pub const IPAD_SAFE_AREA: [f32; 4] = [24.0, 0.0, 20.0, 0.0];

impl State {
    /// Scenes `ipad…`: Touch-Oberfläche, Loop über Takt 3–4, Position darin.
    pub(crate) fn show_sample_ipad(&mut self) {
        self.touch = true;
        self.tap.preview_safe_area = Some(IPAD_SAFE_AREA);
        self.seek(5.0);
        let span = self.bars.span_around(4.0, 7.9);
        self.set_loop(span, true);
    }

    /// Erster Start wie bei leerer Bibliothek: Startbildschirm ohne Song.
    pub(crate) fn show_sample_welcome(&mut self) {
        self.song_key = None;
        self.replace_song(song::Song::empty(), START_TITLE.into(), None);
        self.start_screen = true;
        self.recent.clear();
        // Headless liegt der Start-Song schon in der (nicht gespeicherten) Bibliothek.
        self.library.songs.clear();
    }

    /// Vorgetäuschte Geräte ohne verbundenes Keyboard.
    pub(crate) fn show_sample_devices(&mut self, inputs: &[&str], outputs: &[&str]) {
        let status = DeviceStatus {
            names: inputs.iter().map(|n| n.to_string()).collect(),
            connected: None,
            chosen: None,
            outputs: outputs.iter().map(|n| n.to_string()).collect(),
        };
        self.input.slot.publish(status.clone());
        self.input.status = status;
    }

    /// Scene `start`: Startbildschirm mit festen Beispielen (der letzte nicht gefunden), ohne
    /// Bibliothek und ohne Dateizugriff.
    pub(crate) fn show_sample_start_screen(&mut self) {
        self.song_key = None;
        self.replace_song(song::Song::empty(), START_TITLE.into(), None);
        self.start_screen = true;
        let sample = |i: usize, title: &str, detail: &str, missing: bool| RecentItem {
            key: SongKey(format!("beispiel-{i}")),
            title: title.into(),
            path: PathBuf::from(format!("/Noten/{title}.mid")),
            detail: detail.into(),
            missing,
        };
        self.recent = vec![
            sample(
                0,
                "Queen - Bohemian Rhapsody",
                "5:55 · zuletzt geübt gerade eben",
                false,
            ),
            sample(1, "Für Elise", "2:54 · zuletzt geübt gestern", false),
            sample(
                2,
                "Gymnopédie No. 1",
                "3:20 · zuletzt geübt vor 3 Tagen",
                false,
            ),
            sample(
                3,
                "Ein sehr langer Songtitel, der in der Liste gekürzt werden muss",
                "4:06 · zuletzt geübt vor 2 Wochen",
                false,
            ),
            sample(4, "Alte Etüde", "1:12 · zuletzt geübt vor 3 Monaten", true),
        ];
    }

    /// Headless-Szene `keyboard`: Fake-Gerät, Warte-Modus an, Wiedergabe kurz vor einem
    /// Haltepunkt, dessen Töne gedrückt plus ein falscher (Kontur, grün, rot).
    pub(crate) fn show_sample_keyboard(&mut self) {
        let status = DeviceStatus {
            names: vec!["Digital Piano".into(), "USB MIDI".into()],
            connected: Some("Digital Piano".into()),
            chosen: Some("Digital Piano".into()),
            outputs: vec!["USB MIDI".into()],
        };
        self.input.slot.publish(status.clone());
        self.input.status = status;
        self.input.wait_on = true;
        self.apply_wait();
        let plan = self.timeline.wait_plan();
        let Some(gate) = plan.gates.get(plan.first_from(2.0)).copied() else {
            return;
        };
        self.seek((gate.time - 0.1).max(0.0));
        self.toggle_play();
        let mut keyboard = input::FakeKeyboard::plug(&self.input.feed);
        for key in gate.keys.iter() {
            keyboard.down(key);
        }
        if let Some(wrong) =
            self.timeline.range.iter().find(|&k| {
                !practice::judge(&self.timeline.onsets, gate.time, k, practice::window(1.0))
            })
        {
            keyboard.down(wrong);
        }
    }
}
