//! Die Live-Werte, an die die View bindet, und wie ein [`Frame`] in sie geschrieben wird.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use rune::{Color, Live, LiveText};

use crate::keys::KeyRange;
use crate::practice::KeySet;
use crate::song::pedal::PedalSpan;
use crate::style;
use crate::timeline::{Frame, Timeline, format_signed_time, format_time};

/// So lange bleibt das Feedback (grün/rot) voll stehen, bevor es ausblendet (`Live::pulse`).
pub const FEEDBACK_HOLD: Duration = Duration::from_millis(140);

/// Glow-Farbe, solange eine Taste noch nie geleuchtet hat.
pub const DEFAULT_GLOW: Color = Color {
    r: 0.3,
    g: 0.6,
    b: 1.0,
    a: 1.0,
};

/// Die Live-Werte, an die die View bindet. Klone teilen sich die Werte.
#[derive(Clone)]
pub struct LiveTargets {
    pub roll_offset: Live<[f32; 2]>,
    pub key_glow: Vec<Live<f32>>,
    pub key_color: Vec<Live<Color>>,
    /// Aktuelle Zeit `m:ss` (die Gesamtdauer steht statisch daneben, siehe [`Self::total`]).
    pub time: LiveText,
    /// Aktueller Akkord (leer, wenn keiner erkannt ist).
    pub chord: LiveText,
    /// Nächster Akkord, blass daneben.
    pub next_chord: LiveText,
    /// 1, wenn es einen nächsten Akkord gibt (Pfeil davor), sonst 0.
    pub next_chord_shown: Live<f32>,
    /// Marke auf der Fortschrittsleiste: `[progress × Breite, 0]`.
    pub progress_offset: Live<[f32; 2]>,
    /// Breite der Leiste in Punkten (`f32`-Bits) und zuletzt gezeigter Anteil: Die Breite kennt
    /// nur die View ([`Self::set_progress_width`]), den Anteil nur die Display-Clock.
    progress_width: Arc<AtomicU32>,
    progress: Arc<AtomicU32>,
    /// Gesamtdauer `m:ss`.
    pub total: String,
    /// Leerer Text, einmal angelegt (Setzen ohne Allokation).
    blank: Arc<str>,
    /// Tastenbereich der Arrays (wie [`Timeline::range`]).
    pub range: KeyRange,
    /// Pro Taste: auf dem Keyboard gedrückt (Deckkraft der Kontur, 0 oder 1).
    pub key_pressed: Vec<Live<f32>>,
    /// Pro Taste: Feedback eines Anschlags (Deckkraft, per [`Live::pulse`] kurz an) und seine
    /// Farbe (grün richtig, rot falsch), dazu die Farbe der Beschriftung darauf
    /// ([`style::label_on`]).
    pub key_feedback: Vec<Live<f32>>,
    pub key_feedback_color: Vec<Live<Color>>,
    pub key_feedback_label: Vec<Live<Color>>,
    /// Glow-Farbe pro Stimme (`style::voice_rgb` wiederholt seine Palette), einmal berechnet.
    glow_palette: Arc<[Color]>,
    /// Glow-Farbe pro Stimme (Index = `Song::voices`), wenn gesetzt (Hände abgestuft, siehe
    /// [`Self::with_voice_colors`]); sonst die Palette nach Index.
    voice_colors: Arc<[Color]>,
    /// Pedal-Zeichen über der Klaviatur: 1 getreten, halb bei Halbpedal, 0 oben.
    pub pedal: Live<f32>,
    /// Haltepedal der sichtbaren Stimmen (leer: Zeichen aus), siehe [`Self::with_pedal`].
    pedal_spans: Arc<Vec<PedalSpan>>,
}

/// Was [`LiveTargets::show`] zuletzt gesetzt hat, damit Texte nur bei Änderungen neu gesetzt
/// (und die Zeit nur dann formatiert) wird. `default()` = noch nichts gesetzt.
#[derive(Debug, Default)]
pub struct ShowCache {
    seconds: Option<i32>,
    chords: Option<ChordNames>,
}

/// Aktueller und nächster Akkordname, wie zuletzt gesetzt.
type ChordNames = (Option<Arc<str>>, Option<Arc<str>>);

/// Gleicher Name? Zeiger genügt meist (dieselbe Spanne), sonst Inhalt.
fn same_name(a: &Option<Arc<str>>, b: &Option<Arc<str>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a == b,
        (None, None) => true,
        _ => false,
    }
}

/// Deckkraft des Pedal-Zeichens bei `pos`: ganz getreten 1, Halbpedal 0,5, sonst 0.
fn pedal_opacity(spans: &[PedalSpan], pos: f64) -> f32 {
    let i = spans.partition_point(|s| s.start_s <= pos);
    match spans[..i].iter().rev().take(4).find(|s| pos < s.end_s) {
        Some(s) if s.half => 0.5,
        Some(_) => 1.0,
        None => 0.0,
    }
}

impl LiveTargets {
    pub fn new(timeline: &Timeline) -> LiveTargets {
        let total = format_time(timeline.duration_s.ceil() as u32);
        LiveTargets {
            roll_offset: Live::new([0.0, 0.0]),
            key_glow: (0..timeline.range.len()).map(|_| Live::new(0.0)).collect(),
            key_color: (0..timeline.range.len())
                .map(|_| Live::new(DEFAULT_GLOW))
                .collect(),
            time: LiveText::new(format_time(0)),
            chord: LiveText::new(""),
            next_chord: LiveText::new(""),
            next_chord_shown: Live::new(0.0),
            progress_offset: Live::new([0.0, 0.0]),
            progress_width: Arc::new(AtomicU32::new(0)),
            progress: Arc::new(AtomicU32::new(0)),
            total,
            blank: Arc::from(""),
            range: timeline.range,
            key_pressed: (0..timeline.range.len()).map(|_| Live::new(0.0)).collect(),
            key_feedback: (0..timeline.range.len()).map(|_| Live::new(0.0)).collect(),
            key_feedback_color: (0..timeline.range.len())
                .map(|_| Live::new(style::rgb(style::FEEDBACK_OK)))
                .collect(),
            key_feedback_label: (0..timeline.range.len())
                .map(|_| Live::new(style::rgb(style::label_on(style::FEEDBACK_OK))))
                .collect(),
            glow_palette: style::VOICE_PALETTE
                .iter()
                .map(|&c| style::rgb(c))
                .collect(),
            voice_colors: Arc::from([]),
            pedal: Live::new(0.0),
            pedal_spans: Arc::default(),
        }
    }

    /// Pedal-Zeichen nach diesen Spannen (leer: bleibt aus).
    pub fn with_pedal(mut self, spans: Arc<Vec<PedalSpan>>) -> LiveTargets {
        self.pedal_spans = spans;
        self
    }

    /// Glow pro Stimme in diesen Farben (Index = `Song::voices`).
    pub fn with_voice_colors(mut self, colors: Arc<[Color]>) -> LiveTargets {
        self.voice_colors = colors;
        self
    }

    /// Glow-Farbe einer Taste: Farbe ihrer Stimme (wie `style::voice_rgb`), [`DEFAULT_GLOW`],
    /// solange sie nie geleuchtet hat.
    fn glow_color(&self, voice: Option<usize>) -> Color {
        voice.map_or(DEFAULT_GLOW, |v| {
            self.voice_colors
                .get(v)
                .copied()
                .unwrap_or(self.glow_palette[v % self.glow_palette.len()])
        })
    }

    /// Kontur für die gedrückten Tasten (Tasten außerhalb des Bereichs haben keine).
    pub fn show_pressed(&self, held: KeySet) {
        for (i, live) in self.key_pressed.iter().enumerate() {
            let midi = self.range.first + i as u8;
            live.set(if held.contains(midi) { 1.0 } else { 0.0 });
        }
    }

    /// Feedback für einen Anschlag: kurz grün (`ok`) oder rot auf der Taste.
    pub fn flash(&self, key: u8, ok: bool) {
        if let Some(i) = self.range.index(key) {
            let color = if ok {
                style::FEEDBACK_OK
            } else {
                style::FEEDBACK_WRONG
            };
            self.key_feedback_color[i].set(style::rgb(color));
            self.key_feedback_label[i].set(style::rgb(style::label_on(color)));
            self.key_feedback[i].pulse(1.0, 0.0, FEEDBACK_HOLD);
        }
    }

    /// Breite der Fortschrittsleiste in Punkten. Ruft die View bei jedem Aufbau auf (die
    /// Breite hängt am Fenster) und setzt dabei die Marke für den zuletzt gezeigten Anteil.
    pub fn set_progress_width(&self, width: f32) {
        self.progress_width
            .store(width.to_bits(), Ordering::Relaxed);
        self.place_progress_marker();
    }

    fn place_progress_marker(&self) {
        let width = f32::from_bits(self.progress_width.load(Ordering::Relaxed));
        let progress = f32::from_bits(self.progress.load(Ordering::Relaxed));
        self.progress_offset.set([progress * width, 0.0]);
    }

    /// Setzt alle Live-Werte auf `frame`. `Live::set` weckt das Fenster nur bei Änderungen.
    /// `cache` vermeidet, dass Zeit und Akkorde jeden Tick neu gesetzt werden.
    pub fn show(&self, frame: &Frame, cache: &mut ShowCache) {
        self.roll_offset.set(frame.roll_offset);
        self.progress
            .store(frame.progress.to_bits(), Ordering::Relaxed);
        self.place_progress_marker();
        for (live, &glow) in self.key_glow.iter().zip(&frame.key_glow) {
            live.set(glow);
        }
        for (live, &voice) in self.key_color.iter().zip(&frame.key_voice) {
            live.set(self.glow_color(voice));
        }
        self.pedal
            .set(pedal_opacity(&self.pedal_spans, frame.position_s));
        if cache.seconds != Some(frame.whole_seconds) {
            cache.seconds = Some(frame.whole_seconds);
            self.time.set(format_signed_time(frame.whole_seconds));
        }
        let changed = cache.chords.as_ref().is_none_or(|(chord, next)| {
            !same_name(chord, &frame.chord) || !same_name(next, &frame.next_chord)
        });
        if changed {
            let text = |name: &Option<Arc<str>>| name.clone().unwrap_or_else(|| self.blank.clone());
            self.chord.set(text(&frame.chord));
            self.next_chord.set(text(&frame.next_chord));
            self.next_chord_shown
                .set(if frame.next_chord.is_some() { 1.0 } else { 0.0 });
            cache.chords = Some((frame.chord.clone(), frame.next_chord.clone()));
        }
    }
}
