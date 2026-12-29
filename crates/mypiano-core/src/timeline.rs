//! Anzeige-Zeitleiste: was bei einer Song-Position zu sehen ist (Roll-Offset, leuchtende Tasten
//! mit ihrer Stimme, Zeit, Fortschritt, Akkorde). Rein, ohne Rune: [`Timeline::frame`] ist die
//! eine Funktion „Position → Frame“, die der Display-Clock-Thread und Runes headless `poll`
//! nutzen (die Live-Werte setzt `display::LiveTargets`).

use std::sync::Arc;

use crate::hands::HandMode;
use crate::keys::KeyRange;
use crate::playback::Clock;
use crate::practice::WaitPlan;
use crate::song::Song;
use crate::song::mix::VoiceMix;
use crate::theory::chords::ChordTimeline;

#[derive(Debug, Clone, Copy, PartialEq)]
struct TimedNote {
    midi: u8,
    start: f64,
    end: f64,
    /// Stimme (die UI färbt den Glow in ihrer Farbe).
    voice: usize,
}

/// Was die Display-Clock über den Song wissen muss: die Noten der sichtbaren Stimmen nach
/// Start sortiert, Tastenbereich und Länge.
#[derive(Debug, Clone)]
pub struct Timeline {
    notes: Vec<TimedNote>,
    /// Längste Notendauer: begrenzt, wie weit vor `pos` eine noch klingende Note beginnen kann.
    max_duration: f64,
    pub range: KeyRange,
    /// Tiefste und höchste Note in `range` (Zoom der Klaviatur), `None` ohne Noten.
    pub note_span: Option<(u8, u8)>,
    pub duration_s: f64,
    pub px_per_s: f32,
    /// Akkorde des ganzen Songs (alle Stimmen, unabhängig von der Sichtbarkeit), geteilt.
    pub chords: Arc<ChordTimeline>,
    /// (Beginn, Taste) aller Noten der sichtbaren Stimmen, nach Beginn sortiert: Feedback
    /// ([`crate::practice::judge`]) und Warte-Plan ([`Self::wait_plan`]).
    pub onsets: Vec<(f64, u8)>,
}

/// Live-Werte für eine Position, berechnet von [`Timeline::frame`].
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    /// Verschiebung der Notenebene in Punkten (`[0, pos × px_pro_s]`).
    pub roll_offset: [f32; 2],
    /// Glow pro Taste in `range` (Index = `midi − range.first`): 1 = klingt, 0 = still.
    pub key_glow: Vec<f32>,
    /// Pro Taste die Stimme der zuletzt angeschlagenen klingenden Note (die UI färbt den Glow
    /// in ihrer Farbe). Stille Tasten behalten ihre letzte Stimme (spart Live-Änderungen),
    /// `None` = hat noch nie geleuchtet.
    pub key_voice: Vec<Option<usize>>,
    /// Ganze Sekunden der Position, für die Zeitanzeige.
    /// Abgerundet: im Vorzähler am Songanfang negativ (−2, −1, 0, 1, …).
    pub whole_seconds: i32,
    /// Anteil am ganzen Song (0–1), für die Marke auf der Fortschrittsleiste.
    pub progress: f32,
    /// Akkord an der Position (Name aus der Zeitleiste, geklont ohne Allokation).
    pub chord: Option<Arc<str>>,
    /// Der nächste Akkord danach.
    pub next_chord: Option<Arc<str>>,
    /// Die Position selbst (Song-Sekunden), z. B. für das Pedal-Zeichen.
    pub position_s: f64,
}

impl Timeline {
    /// Nur Noten sichtbarer Stimmen (`mix`; fehlt eine Stimme darin, gilt sie als sichtbar).
    /// `chords` hängt nicht an `mix` und wird nur geteilt (einmal pro Song berechnet, siehe [`Song::chords`]).
    pub fn new(
        song: &Song,
        mix: &[VoiceMix],
        chords: Arc<ChordTimeline>,
        range: KeyRange,
        px_per_s: f32,
    ) -> Timeline {
        let mut notes: Vec<TimedNote> = song
            .notes
            .iter()
            .filter(|n| mix.get(n.voice).is_none_or(|m| m.visible))
            .map(|n| TimedNote {
                midi: n.midi,
                start: n.start_s,
                end: n.end_s(),
                voice: n.voice,
            })
            .collect();
        notes.sort_by(|a, b| a.start.total_cmp(&b.start));
        let max_duration = notes.iter().map(|n| n.end - n.start).fold(0.0, f64::max);
        let note_span = notes
            .iter()
            .map(|n| n.midi)
            .filter(|&m| range.contains(m))
            .fold(None, |acc: Option<(u8, u8)>, m| {
                Some(acc.map_or((m, m), |(lo, hi)| (lo.min(m), hi.max(m))))
            });
        let onsets = notes.iter().map(|n| (n.start, n.midi)).collect();
        Timeline {
            notes,
            max_duration,
            range,
            note_span,
            duration_s: song.duration_s,
            px_per_s,
            chords,
            onsets,
        }
    }

    /// Übemodus: Feedback und Warte-Plan nur für die Noten, auf die `mode` wartet (die geübte
    /// Hand; bei beiden Händen alle sichtbaren Stimmen, wie ohne Aufruf).
    pub fn practicing(mut self, song: &Song, mode: HandMode) -> Timeline {
        self.onsets = self
            .notes
            .iter()
            .filter(|n| song.voices.get(n.voice).is_none_or(|v| mode.waits_for(v)))
            .map(|n| (n.start, n.midi))
            .collect();
        self
    }

    /// Haltepunkte des Warte-Modus für die sichtbaren Stimmen.
    pub fn wait_plan(&self) -> WaitPlan {
        WaitPlan::build(self.onsets.iter().copied())
    }

    /// Ein leerer Frame passender Größe, zum Wiederverwenden mit [`Self::frame_into`].
    pub fn empty_frame(&self) -> Frame {
        Frame {
            roll_offset: [0.0, 0.0],
            key_glow: vec![0.0; self.range.len()],
            key_voice: vec![None; self.range.len()],
            whole_seconds: 0,
            progress: 0.0,
            chord: None,
            next_chord: None,
            position_s: 0.0,
        }
    }

    pub fn frame(&self, pos: f64) -> Frame {
        let mut frame = self.empty_frame();
        self.frame_into(pos, &mut frame);
        frame
    }

    /// Wie [`Self::frame`], aber ohne Allokation (für den 120-Hz-Thread).
    pub fn frame_into(&self, pos: f64, frame: &mut Frame) {
        frame.position_s = pos;
        frame.roll_offset = [0.0, (pos * f64::from(self.px_per_s)) as f32];
        frame.whole_seconds = pos.floor().clamp(-3600.0, 1e6) as i32;
        frame.progress = if self.duration_s > 0.0 {
            (pos / self.duration_s).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        let (chord, next) = self.chords.at(pos);
        frame.chord = chord.map(|c| c.name.clone());
        frame.next_chord = next.map(|c| c.name.clone());
        frame.key_glow.fill(0.0);
        // Nur Noten mit start ∈ [pos − max_duration, pos] können gerade klingen.
        let upto = self.notes.partition_point(|n| n.start <= pos);
        let from = self.notes[..upto].partition_point(|n| n.start < pos - self.max_duration);
        for n in &self.notes[from..upto] {
            if pos < n.end
                && let Some(i) = self.range.index(n.midi)
            {
                frame.key_glow[i] = 1.0;
                frame.key_voice[i] = Some(n.voice); // nach Start sortiert: der spätere gewinnt
            }
        }
    }
}

/// `m:ss` für die Zeitanzeige.
pub fn format_time(seconds: u32) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// Wie [`format_time`], negativ mit Minuszeichen (`−0:02`, Vorzähler am Songanfang).
pub fn format_signed_time(seconds: i32) -> String {
    let abs = format_time(seconds.unsigned_abs());
    if seconds < 0 {
        format!("−{abs}")
    } else {
        abs
    }
}

/// Hält am Songende an. Gibt `true` zurück, wenn dabei angehalten wurde. Nicht, solange ein
/// Loop greift: Dessen Ende liegt auf einem Takt und kann hinter `duration_s` liegen.
pub fn stop_at_end(clock: &dyn Clock, duration_s: f64) -> bool {
    if clock.is_playing() && !clock.is_looping() && clock.position() >= duration_s {
        clock.pause();
        clock.seek(duration_s);
        true
    } else {
        false
    }
}

#[cfg(any(test, feature = "test-support"))]
pub mod tests {
    use super::*;
    use crate::song::{Note, SongInfo, Voice};

    pub fn song(notes: &[(u8, f64, f64)]) -> Song {
        let notes: Vec<Note> = notes
            .iter()
            .map(|&(midi, start_s, duration_s)| Note {
                midi,
                start_s,
                duration_s,
                velocity: 100,
                voice: 0,
                channel: 0,
            })
            .collect();
        Song {
            info: SongInfo::default(),
            keys: Default::default(),
            hands: None,
            hand_edits: Default::default(),
            hand_auto: Default::default(),
            voices: vec![Voice::for_test(0, 0, notes.len())],
            duration_s: notes.iter().map(Note::end_s).fold(0.0, f64::max),
            notes,
            controls: Vec::new(),
            beats: Vec::new(),
        }
    }

    pub fn timeline() -> Timeline {
        // C4 lange ab 0 s, E4 kurz ab 1 s, G4 ab 2 s
        let s = song(&[(60, 0.0, 3.0), (64, 1.0, 0.5), (67, 2.0, 1.0)]);
        Timeline::new(
            &s,
            &[],
            Arc::new(s.chords(crate::theory::NoteNaming::German)),
            KeyRange::for_notes([60, 64, 67]),
            100.0,
        )
    }

    pub fn lit(t: &Timeline, pos: f64) -> Vec<u8> {
        let f = t.frame(pos);
        t.range
            .iter()
            .filter(|&m| f.key_glow[t.range.index(m).unwrap()] > 0.0)
            .collect()
    }

    #[test]
    fn roll_offset_follows_position() {
        let t = timeline();
        assert_eq!(t.frame(0.0).roll_offset, [0.0, 0.0]);
        assert_eq!(t.frame(2.5).roll_offset, [0.0, 250.0]);
    }

    #[test]
    fn sounding_notes_light_their_keys() {
        let t = timeline();
        assert_eq!(lit(&t, 0.0), [60]);
        assert_eq!(lit(&t, 1.2), [60, 64]);
        assert_eq!(lit(&t, 1.5), [60]); // E4 ist genau zu Ende
        assert_eq!(lit(&t, 2.5), [60, 67]);
        assert_eq!(lit(&t, 3.0), Vec::<u8>::new());
        assert_eq!(lit(&t, -1.0), Vec::<u8>::new());
    }

    #[test]
    fn long_notes_before_the_window_still_sound() {
        // Eine lange Note, danach viele kurze: die lange muss trotzdem gefunden werden.
        let mut notes = vec![(48, 0.0, 10.0)];
        notes.extend((0..50).map(|i| (72, 0.1 * f64::from(i), 0.05)));
        let t = Timeline::new(
            &song(&notes),
            &[],
            Arc::default(),
            KeyRange::for_notes([48, 72]),
            100.0,
        );
        assert!(lit(&t, 9.0).contains(&48));
    }

    /// Nur sichtbare Stimmen leuchten, mit ihrer Stimme (die Farbe setzt die UI); bei zwei Stimmen auf einer Taste
    /// gewinnt die später angeschlagene.
    #[test]
    fn hidden_voices_do_not_glow_and_colors_follow_the_voice() {
        let mut s = song(&[(60, 0.0, 2.0), (60, 0.5, 1.0), (64, 0.0, 2.0)]);
        s.notes[1].voice = 1;
        s.notes[2].voice = 2;
        s.voices = (0..3).map(|i| Voice::for_test(i, 0, 1)).collect();
        let mix = [VoiceMix::SHOWN, VoiceMix::SHOWN, VoiceMix::HEARD];
        let t = Timeline::new(&s, &mix, Arc::default(), KeyRange::for_notes([60]), 100.0);
        assert_eq!(lit(&t, 0.2), [60], "Stimme 2 (E4) ist ausgeblendet");
        let c4 = t.range.index(60).unwrap();
        assert_eq!(t.frame(0.2).key_voice[c4], Some(0));
        assert_eq!(t.frame(1.0).key_voice[c4], Some(1), "spätere Note gewinnt");
    }

    /// Übemodus: Feedback und Warte-Plan nur für die geübte Hand, gezeigt wird weiter alles.
    #[test]
    fn practicing_one_hand_keeps_only_its_onsets() {
        use crate::hands::{Hand, HandMode};
        let mut s = song(&[(48, 0.0, 1.0), (72, 0.0, 1.0), (76, 1.0, 1.0)]);
        s.voices = (0..2).map(|i| Voice::for_test(i, 0, 1)).collect();
        s.voices[0].hand = Some(Hand::Right);
        s.voices[1].hand = Some(Hand::Left);
        s.notes[0].voice = 1;
        let range = KeyRange::for_notes([48, 76]);
        let all = Timeline::new(&s, &[], Arc::default(), range, 100.0);
        let right = all.clone().practicing(&s, HandMode::Right);
        assert_eq!(right.onsets, [(0.0, 72), (1.0, 76)]);
        assert_eq!(lit(&right, 0.5), [48, 72], "die linke Hand leuchtet weiter");
        let left = all.clone().practicing(&s, HandMode::Left);
        assert_eq!(left.onsets, [(0.0, 48)]);
        assert_eq!(
            all.clone().practicing(&s, HandMode::Both).onsets,
            all.onsets
        );
    }

    #[test]
    fn time_display() {
        assert_eq!(format_time(0), "0:00");
        assert_eq!(format_time(75), "1:15");
        assert_eq!(timeline().frame(1.9).whole_seconds, 1);
        // Vorzähler am Songanfang: abgerundet, mit Minus.
        assert_eq!(timeline().frame(-0.3).whole_seconds, -1);
        assert_eq!(format_signed_time(-2), "−0:02");
        assert_eq!(format_signed_time(0), "0:00");
        let f = timeline().frame(-1.5);
        assert_eq!((f.progress, f.roll_offset), (0.0, [0.0, -150.0]));
    }

    #[test]
    fn playback_stops_at_the_end() {
        let c = crate::playback::VirtualClock::new();
        c.play();
        c.set_time(2.0);
        assert!(!stop_at_end(&c, 3.0));
        c.set_time(3.5);
        assert!(stop_at_end(&c, 3.0));
        assert!(!c.is_playing());
        assert_eq!(c.position(), 3.0);
    }
}
