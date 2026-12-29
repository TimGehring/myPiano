//! Sequencer: macht aus dem Song MIDI-Events für den Synth.

use crate::song::{ControlKind, Song};

use super::count_in::{CLICK_CHANNEL, Click};
use super::*;

/// Eine MIDI-Nachricht an den Synth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MidiEvent {
    NoteOn {
        channel: u8,
        key: u8,
        velocity: u8,
    },
    NoteOff {
        channel: u8,
        key: u8,
    },
    Control {
        channel: u8,
        kind: ControlKind,
    },
    /// Alle Stimmen sofort aus, alle Kanäle auf Grundzustand (Instrument 0, Regler Standard).
    /// Kommt bei jedem Seek, danach stellt der Sequencer den Zustand an der neuen Position her.
    Reset,
    /// Loop-Umbruch: Instrumente (Bank Select + Program Change) aller benutzten Kanäle neu
    /// senden. Nur für ein externes Gerät (`midi_out`), der interne Synth ignoriert es.
    Chase,
    /// Pause oder Haltepunkt: All Notes Off auf allen benutzten Kanälen. Die Noten hat der
    /// Sequencer schon einzeln losgelassen; das ist die Sicherung für ein externes Gerät
    /// (`midi_out`), der interne Synth ignoriert es.
    AllNotesOff,
}

#[derive(Debug, Clone, Copy)]
struct SeqNote {
    key: u8,
    channel: u8,
    velocity: u8,
    voice: usize,
    start: f64,
    end: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum EventKind {
    /// Index in `Sequencer::controls`. Zuerst: Instrument vor der Note zur selben Zeit.
    Control(usize),
    /// Index in `Sequencer::notes`. NoteOff vor NoteOn: dieselbe Taste kann neu anschlagen.
    Off(usize),
    On(usize),
}

#[derive(Debug, Clone, Copy)]
struct SeqEvent {
    time: f64,
    kind: EventKind,
}

/// Regler pro Kanal: Controller 0–119, dann Pitch Bend, zuletzt Program (so kommt beim
/// Wiederherstellen Bank Select vor Program Change).
const SLOTS_PER_CHANNEL: usize = 122;
const CONTROL_SLOTS: usize = 16 * SLOTS_PER_CHANNEL;

/// Slot eines Reglers, `None` für Kanäle ≥ 16.
fn control_slot(channel: u8, kind: ControlKind) -> Option<usize> {
    let index = match kind {
        ControlKind::Controller { controller, .. } => usize::from(controller.min(119)),
        ControlKind::PitchBend(_) => 120,
        ControlKind::Program(_) => 121,
    };
    (channel < 16).then(|| usize::from(channel) * SLOTS_PER_CHANNEL + index)
}

/// RPN/NRPN-Auswahl und Data Entry: Folgen, deren Reihenfolge zählt. Ein einzelner
/// zurückgesetzter Wert (z. B. Data Entry 0 bei gewähltem RPN 0) verstellte den Pitch-Bend-
/// Bereich. Diese Regler stellt der Loop nicht wieder her.
fn is_parameter_controller(controller: u8) -> bool {
    matches!(controller, 6 | 38 | 96..=101)
}

fn is_parameter_kind(kind: ControlKind) -> bool {
    matches!(kind, ControlKind::Controller { controller, .. } if is_parameter_controller(controller))
}

/// Grundwert eines Reglers (wie nach `Reset`), wenn er vor A nie gesetzt wurde.
fn control_default(slot: usize) -> Option<ControlKind> {
    match slot % SLOTS_PER_CHANNEL {
        121 => Some(ControlKind::Program(0)),
        120 => Some(ControlKind::PitchBend(8192)),
        c => {
            let controller = c as u8;
            let value = match controller {
                7 => 100,
                10 => 64,
                11 => 127,
                c if is_parameter_controller(c) => return None,
                _ => 0,
            };
            Some(ControlKind::Controller { controller, value })
        }
    }
}

/// Pedale, die Töne halten: Haltepedal (CC64) und Sostenuto (CC66). Der Sequencer führt ihren
/// Stand pro Kanal mit, damit er sie beim Anhalten lösen und danach wiederherstellen kann
/// (siehe `docs/design/dynamics.md`). Das Leise-Pedal (CC67) hält nichts und läuft normal mit.
const HOLD_PEDALS: [u8; 2] = [64, 66];

fn hold_pedal_index(controller: u8) -> Option<usize> {
    HOLD_PEDALS.iter().position(|&c| c == controller)
}

/// Stand der haltenden Pedale (Kanal × [`HOLD_PEDALS`]).
#[derive(Debug, Clone, Copy, Default)]
struct Pedals {
    /// Wie der Song sie an der Position will.
    song: [[u8; 2]; 16],
    /// Was der Synth gerade hat (nach `Reset` alles 0). Weicht nach dem Lösen vom Song ab.
    sent: [[u8; 2]; 16],
}

/// CC7-Wert × Gain, gerundet (0–127).
fn scaled_volume(value: u8, gain: f32) -> u8 {
    (f32::from(value.min(127)) * gain.clamp(0.0, 1.0)).round() as u8
}

/// Spielt einen Song als MIDI-Events ab, in Song-Sekunden (das Tempo kennt er nicht).
///
/// Echtzeitsicher: Alles wird in [`Sequencer::new`] vorab angelegt, `advance`, `seek` und
/// `set_voice_gain` allokieren nicht und geben die Events an einen Callback.
///
/// Noten kommen aus den gepaarten `Song::notes`, nicht aus den rohen NoteOn/Off. So klingt
/// genau das, was die Roll zeigt (siehe [[0004-noten-paarung]]).
pub struct Sequencer {
    notes: Vec<SeqNote>,
    controls: Vec<(f64, u8, ControlKind)>,
    events: Vec<SeqEvent>,
    /// Längste Note: begrenzt, wie weit vor `pos` eine noch klingende Note beginnen kann.
    max_duration: f64,
    /// Pro Note: NoteOn wurde gesendet, NoteOff noch nicht.
    pub(super) sounding: Vec<bool>,
    gains: Vec<f32>,
    /// Nächstes Event in `events`.
    cursor: usize,
    /// Position; bei aktivem Loop kann sie zwischen zwei `advance` genau auf B stehen (der
    /// Umbruch kommt dann am Anfang des nächsten, siehe [`Self::advance`]).
    pos: f64,
    /// Eingestellter Loop.
    loop_span: Option<LoopSpan>,
    /// Der Loop greift im laufenden Abschnitt (siehe [`LoopSpan`]).
    engaged: bool,
    /// Regler-Werte, die beim Umbruch den Stand bei A herstellen (vorab angelegt, Kapazität
    /// [`CONTROL_SLOTS`]).
    restore: Vec<(u8, ControlKind)>,
    /// Arbeitsspeicher für [`Self::set_loop`]: letzter Wert vor A pro Slot, Slot in [A, B)
    /// geändert.
    slot_before: Vec<Option<ControlKind>>,
    slot_touched: Vec<bool>,
    /// Externes Gerät: Lautstärke pro Kanal über CC7 statt über die Velocity (siehe
    /// [`Sequencer::with_channel_volume`]).
    volume: Option<ChannelVolume>,
    /// Scharfer Vorzähler: darin sind die Song-Noten stumm, und es klickt (gesetzt von
    /// [`Self::seek_counted`] und vom Umbruch eines Loops mit Vorzähler).
    armed: Option<CountIn>,
    /// Nächster Klick des scharfen Vorzählers (Index).
    next_click: u32,
    /// Taste des klingenden Klicks (Kanal [`CLICK_CHANNEL`]).
    click_key: Option<u8>,
    /// Loop-Umbrüche seit dem Anlegen.
    wraps: u64,
    /// Haltepedal und Sostenuto pro Kanal.
    pedals: Pedals,
}

/// Lautstärke einer Stimme als CC7 ihres Kanals (externes Gerät, [[0013-externes-midi-geraet-als-klangquelle]]).
/// Die Velocity bleibt, wie sie im Song steht; gesendet wird `CC7 des Songs × Gain`.
#[derive(Debug, Clone)]
struct ChannelVolume {
    /// Kanal jeder Stimme (Index = Stimme).
    voice_channel: Vec<u8>,
    /// Letzter CC7 des Songs pro Kanal (Grundwert 100 wie nach `Reset`).
    song_cc7: [u8; 16],
    /// Kanäle, die seit dem letzten Seek einen CC7 bekommen haben (Bit = Kanal).
    sent: u16,
}

/// CC7 nach `Reset` (General MIDI).
const DEFAULT_VOLUME: u8 = 100;

impl Sequencer {
    pub fn new(song: &Song) -> Sequencer {
        let mut notes: Vec<SeqNote> = song
            .notes
            .iter()
            .map(|n| SeqNote {
                key: n.midi,
                channel: n.channel,
                velocity: n.velocity,
                voice: n.voice,
                start: n.start_s,
                end: n.end_s(),
            })
            .collect();
        notes.sort_by(|a, b| a.start.total_cmp(&b.start));
        let controls: Vec<_> = song
            .controls
            .iter()
            .map(|c| (c.time_s, c.channel, c.kind))
            .collect();
        let mut events = Vec::with_capacity(notes.len() * 2 + controls.len());
        events.extend(controls.iter().enumerate().map(|(i, c)| SeqEvent {
            time: c.0,
            kind: EventKind::Control(i),
        }));
        for (i, n) in notes.iter().enumerate() {
            events.push(SeqEvent {
                time: n.start,
                kind: EventKind::On(i),
            });
            events.push(SeqEvent {
                time: n.end,
                kind: EventKind::Off(i),
            });
        }
        // Stabil: Controls bleiben in Song-Reihenfolge (RPN-Folgen o. ä.).
        events.sort_by(|a, b| {
            a.time.total_cmp(&b.time).then_with(|| {
                let class = |k: EventKind| match k {
                    EventKind::Control(_) => 0,
                    EventKind::Off(_) => 1,
                    EventKind::On(_) => 2,
                };
                class(a.kind).cmp(&class(b.kind))
            })
        });
        let max_duration = notes.iter().map(|n| n.end - n.start).fold(0.0, f64::max);
        let voice_count = song
            .voices
            .len()
            .max(notes.iter().map(|n| n.voice + 1).max().unwrap_or(0));
        Sequencer {
            sounding: vec![false; notes.len()],
            gains: vec![1.0; voice_count],
            notes,
            controls,
            events,
            max_duration,
            cursor: 0,
            pos: 0.0,
            loop_span: None,
            engaged: false,
            restore: Vec::with_capacity(CONTROL_SLOTS),
            slot_before: vec![None; CONTROL_SLOTS],
            slot_touched: vec![false; CONTROL_SLOTS],
            volume: None,
            armed: None,
            next_click: 0,
            click_key: None,
            wraps: 0,
            pedals: Pedals::default(),
        }
    }

    /// Der scharfe Vorzähler, falls die Position in ihm liegt.
    pub fn count_in(&self) -> Option<CountIn> {
        self.armed
    }

    /// Loop-Umbrüche seit dem Anlegen (für „Tempo steigern“).
    pub fn wraps(&self) -> u64 {
        self.wraps
    }

    /// Ab wo der Warte-Modus Haltepunkte sucht: die Position, im scharfen Vorzähler dessen
    /// Ende (der Vorlauf wartet nie).
    pub fn wait_from(&self) -> f64 {
        let pos = self.position();
        self.armed
            .filter(|c| c.contains(pos))
            .map_or(pos, |c| c.end)
    }

    /// Für ein externes Gerät: Gains pro Stimme wirken über CC7 ihres Kanals (`round(CC7 des
    /// Songs × Gain)`), nicht über die Velocity. Stumm (Gain 0) heißt: Noten der Stimme werden
    /// nicht gesendet. `song` sollte schon auf eigene Kanäle pro Stimme verteilt sein
    /// (`midi_out::device_song`); teilen sich Stimmen einen Kanal, gilt der größte Gain.
    pub fn with_channel_volume(song: &Song) -> Sequencer {
        let mut seq = Sequencer::new(song);
        let mut voice_channel = vec![0u8; seq.gains.len()];
        for n in &song.notes {
            if let Some(c) = voice_channel.get_mut(n.voice) {
                *c = n.channel & 0x0f;
            }
        }
        seq.volume = Some(ChannelVolume {
            voice_channel,
            song_cc7: [DEFAULT_VOLUME; 16],
            sent: 0,
        });
        seq
    }

    /// Gain eines Kanals im CC7-Modus: der größte seiner hörbaren Stimmen. Stumme Stimmen
    /// zählen nicht (sie senden ohnehin keine Noten): Ist keine hörbar, bleibt der Kanal beim
    /// Wert des Songs (1). Sonst verschluckte „Schlagzeug stumm“ den Klick des Vorzählers, der
    /// auch auf Kanal 10 liegt.
    fn channel_gain(&self, channel: u8) -> f32 {
        let Some(v) = &self.volume else {
            return 1.0;
        };
        v.voice_channel
            .iter()
            .zip(&self.gains)
            .filter(|(c, g)| **c == channel && **g > 0.0)
            .map(|(_, g)| *g)
            .reduce(f32::max)
            .unwrap_or(1.0)
    }

    /// Ein Regler an den Synth. Im CC7-Modus wird die Lautstärke mit dem Gain des Kanals
    /// skaliert (und der Wert des Songs gemerkt).
    fn control(&mut self, channel: u8, kind: ControlKind, out: &mut impl FnMut(MidiEvent)) {
        let kind = match (kind, self.volume.is_some()) {
            (
                ControlKind::Controller {
                    controller: 7,
                    value,
                },
                true,
            ) => {
                if let Some(v) = self.volume.as_mut() {
                    v.song_cc7[usize::from(channel & 0x0f)] = value;
                    v.sent |= 1 << (channel & 0x0f);
                }
                ControlKind::Controller {
                    controller: 7,
                    value: scaled_volume(value, self.channel_gain(channel)),
                }
            }
            _ => kind,
        };
        if let ControlKind::Controller { controller, value } = kind
            && let Some(i) = hold_pedal_index(controller)
            && channel < 16
        {
            let audible = self.channel_audible(channel);
            let c = usize::from(channel);
            self.pedals.song[c][i] = value;
            // Schon so (z. B. 0 nach `Reset`) oder Kanal stumm: nichts senden.
            if self.pedals.sent[c][i] == value || !audible {
                return;
            }
            self.pedals.sent[c][i] = value;
        }
        out(MidiEvent::Control { channel, kind });
    }

    /// Hat der Kanal eine hörbare Stimme? Nur im CC7-Modus kann er ganz stumm sein; ein Kanal
    /// ohne Stimme (Klick) gilt als hörbar.
    fn channel_audible(&self, channel: u8) -> bool {
        let Some(v) = &self.volume else {
            return true;
        };
        let mut any = false;
        for (&c, &g) in v.voice_channel.iter().zip(&self.gains) {
            if c == channel {
                if g > 0.0 {
                    return true;
                }
                any = true;
            }
        }
        !any
    }

    /// Haltende Pedale lösen (alle Kanäle oder nur `only`): Losgelassene Noten klingen dann aus.
    /// Der Stand des Songs bleibt gemerkt, [`Self::restore_pedals`] stellt ihn wieder her.
    fn lift_pedals(&mut self, only: Option<u8>, out: &mut impl FnMut(MidiEvent)) {
        for channel in 0..16u8 {
            if only.is_some_and(|o| o != channel) {
                continue;
            }
            for (i, &controller) in HOLD_PEDALS.iter().enumerate() {
                let sent = &mut self.pedals.sent[usize::from(channel)][i];
                if *sent != 0 {
                    *sent = 0;
                    out(MidiEvent::Control {
                        channel,
                        kind: ControlKind::Controller {
                            controller,
                            value: 0,
                        },
                    });
                }
            }
        }
    }

    /// Haltende Pedale wieder auf den Stand des Songs (stumme Kanäle nicht).
    fn restore_pedals(&mut self, only: Option<u8>, out: &mut impl FnMut(MidiEvent)) {
        for channel in 0..16u8 {
            if only.is_some_and(|o| o != channel) || !self.channel_audible(channel) {
                continue;
            }
            let c = usize::from(channel);
            for (i, &controller) in HOLD_PEDALS.iter().enumerate() {
                let value = self.pedals.song[c][i];
                if self.pedals.sent[c][i] != value {
                    self.pedals.sent[c][i] = value;
                    out(MidiEvent::Control {
                        channel,
                        kind: ControlKind::Controller { controller, value },
                    });
                }
            }
        }
    }

    /// CC7-Modus: Kanäle, deren Gain nicht 1 ist, bekommen ihre skalierte Lautstärke (nach
    /// `Reset` steht das Gerät auf dem ungeskalierten Grundwert).
    fn send_channel_volumes(&mut self, out: &mut impl FnMut(MidiEvent)) {
        let Some(v) = &self.volume else {
            return;
        };
        let mut channels: Vec<u8> = Vec::new();
        for &c in &v.voice_channel {
            if !channels.contains(&c) {
                channels.push(c);
            }
        }
        let (song_cc7, sent) = (v.song_cc7, v.sent);
        for c in channels {
            let gain = self.channel_gain(c);
            if gain < 1.0 && sent & (1 << c) == 0 {
                out(MidiEvent::Control {
                    channel: c,
                    kind: ControlKind::Controller {
                        controller: 7,
                        value: scaled_volume(song_cc7[usize::from(c)], gain),
                    },
                });
            }
        }
    }

    /// Aktuelle Position in Song-Sekunden (steht sie genau auf B eines aktiven Loops, ist das
    /// schon A).
    pub fn position(&self) -> f64 {
        match self.engaged_loop() {
            Some(l) => l.fold(self.pos),
            None => self.pos,
        }
    }

    /// Position ohne Falten: Bei aktivem Loop kann sie auf oder (nach einem Loop-Wechsel)
    /// hinter B liegen; der Umbruch kommt mit dem nächsten `advance`.
    pub fn unfolded_position(&self) -> f64 {
        self.pos
    }

    /// Der Loop, wenn er im laufenden Abschnitt greift.
    pub fn engaged_loop(&self) -> Option<LoopSpan> {
        self.loop_span.filter(|_| self.engaged)
    }

    /// Geht `song_dt` Song-Sekunden weiter und gibt alle Events in `[pos, pos + song_dt)` aus.
    /// Mit aktivem Loop: Events bis B, dann der Umbruch ([`Self::wrap`]), dann weiter ab A.
    /// Endet der Schritt genau auf B, kommt der Umbruch erst am Anfang des nächsten Aufrufs:
    /// Der `Transport` sendet Events am Anfang eines Render-Blocks, so fällt der Umbruch auf
    /// das Sample, an dem B erreicht ist.
    pub fn advance(&mut self, song_dt: f64, out: &mut impl FnMut(MidiEvent)) {
        let mut remaining = song_dt.max(0.0);
        loop {
            let Some(l) = self.engaged_loop() else {
                let end = self.pos + remaining;
                self.emit_until(end, out);
                self.pos = end;
                return;
            };
            if self.pos >= l.end {
                remaining += self.pos - l.end;
                self.wrap(l, out);
            }
            let end = self.pos + remaining;
            if end <= l.end {
                self.emit_until(end, out);
                self.pos = end;
                return;
            }
            self.emit_until(l.end, out);
            remaining = end - l.end;
            self.pos = l.end;
        }
    }

    /// Events < `end`. Im scharfen Vorzähler stumm mit Klicks; wer sein Ende überschreitet,
    /// verlässt ihn ([`Self::leave_count_in`]) und spielt normal weiter.
    fn emit_until(&mut self, end: f64, out: &mut impl FnMut(MidiEvent)) {
        if let Some(c) = self.armed {
            self.emit_counted(end.min(c.end), c, out);
            if end <= c.end {
                return;
            }
            self.leave_count_in(c, out);
        }
        self.emit_plain(end, out);
    }

    /// Im Vorzähler: Song-Events < `upto` ohne NoteOn (Regler laufen weiter, damit die
    /// Instrumente danach stimmen), dazwischen die Klicks in zeitlicher Reihenfolge.
    fn emit_counted(&mut self, upto: f64, c: CountIn, out: &mut impl FnMut(MidiEvent)) {
        loop {
            let event = self
                .events
                .get(self.cursor)
                .copied()
                .filter(|e| e.time < upto);
            let click = c.click(self.next_click).filter(|k| k.time < upto);
            match (event, click) {
                (None, None) => return,
                (Some(e), Some(k)) if e.time < k.time => self.emit_muted(e.kind, out),
                (_, Some(k)) => self.emit_click(k, out),
                (Some(e), None) => self.emit_muted(e.kind, out),
            }
        }
    }

    fn emit_muted(&mut self, kind: EventKind, out: &mut impl FnMut(MidiEvent)) {
        self.cursor += 1;
        if !matches!(kind, EventKind::On(_)) {
            self.emit(kind, out);
        }
    }

    fn emit_click(&mut self, click: Click, out: &mut impl FnMut(MidiEvent)) {
        self.release_click(out);
        out(MidiEvent::NoteOn {
            channel: CLICK_CHANNEL,
            key: click.key(),
            velocity: click.velocity(),
        });
        self.click_key = Some(click.key());
        self.next_click += 1;
    }

    fn release_click(&mut self, out: &mut impl FnMut(MidiEvent)) {
        if let Some(key) = self.click_key.take() {
            out(MidiEvent::NoteOff {
                channel: CLICK_CHANNEL,
                key,
            });
        }
    }

    /// Ende des Vorzählers: Klick los, Noten, die über sein Ende klingen, anschlagen (wie bei A).
    fn leave_count_in(&mut self, c: CountIn, out: &mut impl FnMut(MidiEvent)) {
        self.armed = None;
        self.release_click(out);
        self.strike_held(c.end, out);
    }

    /// Schärft einen Vorzähler, der an `pos` beginnt oder `pos` enthält.
    fn arm(&mut self, count_in: Option<CountIn>, pos: f64) {
        self.armed = count_in.filter(|c| c.contains(pos));
        self.next_click = self.armed.map_or(0, |c| c.click_index_at(pos));
    }

    fn emit_plain(&mut self, end: f64, out: &mut impl FnMut(MidiEvent)) {
        while let Some(&event) = self.events.get(self.cursor) {
            if event.time >= end {
                break;
            }
            self.cursor += 1;
            self.emit(event.kind, out);
        }
    }

    /// Bis genau `target` vorrücken (Events < `target`), ohne Loop-Umbruch: `target` darf
    /// höchstens B eines aktiven Loops sein. Für den Warte-Modus, der genau vor einem
    /// Haltepunkt stehen muss (`pos + Abstand` träfe ihn nicht immer auf das Bit genau).
    pub fn advance_to(&mut self, target: f64, out: &mut impl FnMut(MidiEvent)) {
        debug_assert!(target >= self.pos, "advance_to rückwärts");
        debug_assert!(
            self.engaged_loop().is_none_or(|l| target <= l.end),
            "advance_to über B"
        );
        self.emit_until(target, out);
        self.pos = target;
    }

    /// Steht ein Umbruch an (Position auf oder hinter B eines aktiven Loops), jetzt umbrechen.
    /// `true`, wenn umgebrochen wurde.
    pub fn wrap_if_due(&mut self, out: &mut impl FnMut(MidiEvent)) -> bool {
        let Some(l) = self.engaged_loop() else {
            return false;
        };
        if self.pos < l.end {
            return false;
        }
        let over = self.pos - l.end;
        self.wrap(l, out);
        self.emit_until(self.pos + over, out);
        self.pos += over;
        true
    }

    /// Schlägt neu an, was an der Position klingt (Start davor, Ende danach). Nur gültig, wenn
    /// nichts klingt (nach [`Self::release_all`]); der Warte-Modus nach dem Halten.
    pub fn restrike_held(&mut self, out: &mut impl FnMut(MidiEvent)) {
        self.restore_pedals(None, out);
        self.strike_held(self.pos, out);
    }

    /// Umbruch an B: klingende Noten mit NoteOff loslassen und das Pedal lösen (kein `Reset`,
    /// damit sie ausklingen), Regler auf den Stand bei A, Pedal wie bei A, gehaltene Noten bei A
    /// neu anschlagen. Was genau auf A beginnt, kommt regulär über den Cursor.
    /// Mit Vorzähler (`l.count_in`) geht es an dessen Beginn weiter, scharf (stumm, Klicks).
    fn wrap(&mut self, l: LoopSpan, out: &mut impl FnMut(MidiEvent)) {
        self.release_all(out);
        // Erst die Instrumente der Stelle B (= bei A, außer sie ändern sich in [A, B)), dann
        // die Wiederherstellung der in [A, B) geänderten.
        out(MidiEvent::Chase);
        for i in 0..self.restore.len() {
            let (channel, kind) = self.restore[i];
            self.control(channel, kind, out);
        }
        self.restore_pedals(None, out);
        let target = l.wrap_start();
        self.wraps += 1;
        self.arm(l.count_in, target);
        self.strike_held(target, out);
        self.cursor = self.events.partition_point(|e| e.time < target);
        self.pos = target;
    }

    /// Schlägt an, was an `pos` klingt (Start vor `pos`, Ende danach). Im scharfen Vorzähler
    /// nichts (dort ist es stumm).
    fn strike_held(&mut self, pos: f64, out: &mut impl FnMut(MidiEvent)) {
        if self.armed.is_some_and(|c| c.contains(pos)) {
            return;
        }
        let upto = self.notes.partition_point(|n| n.start < pos);
        let from = self.notes[..upto].partition_point(|n| n.start < pos - self.max_duration);
        for i in from..upto {
            if self.notes[i].end > pos {
                self.note_on(i, out);
            }
        }
    }

    /// Loop setzen (`None` = keiner). Greift, wenn `shown` vor B liegt: die Position, die die
    /// UI gerade zeigt. Der Sequencer ist dem Gehörten um Latenz + Puffer voraus und kann B
    /// schon hinter sich haben; dann bricht er beim nächsten `advance` sofort um. Steht ein
    /// Umbruch des alten Loops an (Position genau auf B), kommt er vorher. Bereitet die
    /// Regler-Wiederherstellung vor: Für jeden Regler, der in [A, B) geändert wird, der Wert
    /// vor A, sonst der Grundwert. Echtzeitsicher: nur vorab angelegte Puffer.
    pub fn set_loop(
        &mut self,
        span: Option<LoopSpan>,
        shown: f64,
        out: &mut impl FnMut(MidiEvent),
    ) {
        if let Some(l) = self.engaged_loop()
            && self.pos >= l.end
        {
            let over = self.pos - l.end;
            self.wrap(l, out);
            self.emit_until(self.pos + over, out);
            self.pos += over;
        }
        self.loop_span = span;
        self.engaged = LoopSpan::engages_at(span, shown.min(self.pos)).is_some();
        self.restore.clear();
        let Some(l) = span else {
            return;
        };
        self.slot_before.fill(None);
        self.slot_touched.fill(false);
        let from = l.wrap_start();
        for &(time, channel, kind) in &self.controls {
            if time >= l.end {
                break;
            }
            if let Some(slot) = control_slot(channel, kind) {
                if time < from {
                    self.slot_before[slot] = Some(kind);
                } else {
                    self.slot_touched[slot] = true;
                }
            }
        }
        for (slot, &touched) in self.slot_touched.iter().enumerate() {
            let index = slot % SLOTS_PER_CHANNEL;
            if !touched || (index < 120 && is_parameter_controller(index as u8)) {
                continue;
            }
            if let Some(kind) = self.slot_before[slot].or_else(|| control_default(slot)) {
                self.restore.push(((slot / SLOTS_PER_CHANNEL) as u8, kind));
            }
        }
    }

    /// Springt nach `pos`: [`MidiEvent::Reset`], dann Instrumente und Regler wie an `pos`,
    /// dann neu angeschlagen, was an `pos` klingt (Start vor `pos`, Ende danach). Was genau
    /// bei `pos` beginnt, kommt mit dem nächsten `advance`.
    pub fn seek(&mut self, pos: f64, out: &mut impl FnMut(MidiEvent)) {
        self.seek_armed(pos.max(0.0), None, true, out);
    }

    /// Wie [`Self::seek`], aber ohne anzuschlagen: für einen Sprung im Stand. Instrumente und
    /// Regler stehen danach wie an `pos`, es klingt nichts (anschlagen und gleich wieder
    /// loslassen gäbe im Synth und am MIDI-Gerät einen kurzen Ton).
    pub fn seek_silent(&mut self, pos: f64, out: &mut impl FnMut(MidiEvent)) {
        self.seek_armed(pos.max(0.0), None, false, out);
    }

    /// Wie [`Self::seek`], aber an den Beginn des Vorzählers (darf negativ sein), scharf: bis
    /// zu seinem Ende stumm mit Klicks.
    pub fn seek_counted(&mut self, count_in: CountIn, out: &mut impl FnMut(MidiEvent)) {
        self.seek_armed(count_in.start, Some(count_in), true, out);
    }

    fn seek_armed(
        &mut self,
        pos: f64,
        count_in: Option<CountIn>,
        strike: bool,
        out: &mut impl FnMut(MidiEvent),
    ) {
        self.release_click(out);
        self.arm(count_in, pos);
        out(MidiEvent::Reset);
        self.sounding.fill(false);
        self.pedals = Pedals::default();
        if let Some(v) = self.volume.as_mut() {
            v.song_cc7 = [DEFAULT_VOLUME; 16];
            v.sent = 0;
        }
        // Pro Regler nur der letzte Wert vor `pos` (in Slot-Reihenfolge: Bank vor Program).
        // RPN/NRPN-Folgen zählen in ihrer Reihenfolge, die gehen vollständig vorab.
        self.slot_before.fill(None);
        for i in 0..self.controls.len() {
            let (time, channel, kind) = self.controls[i];
            if time >= pos {
                break;
            }
            match control_slot(channel, kind) {
                Some(slot) if !is_parameter_kind(kind) => self.slot_before[slot] = Some(kind),
                _ => self.control(channel, kind, out),
            }
        }
        for slot in 0..CONTROL_SLOTS {
            if let Some(kind) = self.slot_before[slot] {
                self.control((slot / SLOTS_PER_CHANNEL) as u8, kind, out);
            }
        }
        self.send_channel_volumes(out);
        if strike {
            self.strike_held(pos, out);
        }
        self.cursor = self.events.partition_point(|e| e.time < pos);
        self.pos = pos;
        self.engaged = LoopSpan::engages_at(self.loop_span, pos).is_some();
    }

    /// Setzt die Position, ohne Events zu senden. Nur gültig, wenn nichts klingt (nach
    /// [`Self::release_all`]). Instrumente und Regler zwischen alter und neuer Position stellt
    /// erst der nächste [`Self::seek`] her; der `Transport` macht das bei Play.
    pub fn set_position(&mut self, pos: f64) {
        debug_assert!(
            !self.sounding.iter().any(|&s| s),
            "set_position mit klingenden Noten"
        );
        let pos = pos.max(0.0);
        self.armed = None;
        self.cursor = self.events.partition_point(|e| e.time < pos);
        self.pos = pos;
        self.engaged = LoopSpan::engages_at(self.loop_span, pos).is_some();
    }

    /// Lässt alle klingenden Noten los (mit Release) und löst die haltenden Pedale, damit sie
    /// auch wirklich ausklingen, z. B. bei Pause. Auch den Klick. Weiter geht es mit `seek`
    /// (Play) oder [`Self::restrike_held`] (Warte-Modus), beide stellen das Pedal wieder her.
    pub fn release_all(&mut self, out: &mut impl FnMut(MidiEvent)) {
        self.release_click(out);
        for i in 0..self.notes.len() {
            self.note_off(i, out);
        }
        self.lift_pedals(None, out);
    }

    /// Lautstärke einer Stimme, 0 = stumm, 1 = original. Im CC7-Modus (jede Klangquelle der App)
    /// über CC7 ihres Kanals, sonst über die Velocity neuer Noten. Bei 0 verstummen auch die
    /// gerade klingenden Noten der Stimme; ist ihr Kanal dann ganz stumm, wird sein Pedal
    /// gelöst (sonst hielte es die Töne) und beim Wiedereinschalten wiederhergestellt.
    pub fn set_voice_gain(&mut self, voice: usize, gain: f32, out: &mut impl FnMut(MidiEvent)) {
        let Some(g) = self.gains.get_mut(voice) else {
            return;
        };
        *g = if gain.is_finite() {
            gain.clamp(0.0, 1.0)
        } else {
            1.0
        };
        if *g == 0.0 {
            for i in 0..self.notes.len() {
                if self.notes[i].voice == voice {
                    self.note_off(i, out);
                }
            }
        }
        if let Some(channel) = self
            .volume
            .as_ref()
            .and_then(|v| v.voice_channel.get(voice).copied())
        {
            if self.channel_audible(channel) {
                self.restore_pedals(Some(channel), out);
            } else {
                self.lift_pedals(Some(channel), out);
            }
        }
        if let Some(v) = &self.volume
            && let Some(&channel) = v.voice_channel.get(voice)
        {
            let value = scaled_volume(v.song_cc7[usize::from(channel)], self.channel_gain(channel));
            out(MidiEvent::Control {
                channel,
                kind: ControlKind::Controller {
                    controller: 7,
                    value,
                },
            });
        }
    }

    #[cfg(test)]
    pub fn voice_gain(&self, voice: usize) -> Option<f32> {
        self.gains.get(voice).copied()
    }

    fn emit(&mut self, kind: EventKind, out: &mut impl FnMut(MidiEvent)) {
        match kind {
            EventKind::Control(i) => {
                let (_, channel, kind) = self.controls[i];
                self.control(channel, kind, out);
            }
            EventKind::On(i) => self.note_on(i, out),
            EventKind::Off(i) => self.note_off(i, out),
        }
    }

    fn note_on(&mut self, i: usize, out: &mut impl FnMut(MidiEvent)) {
        let n = self.notes[i];
        let gain = self.gains.get(n.voice).copied().unwrap_or(1.0);
        if gain <= 0.0 {
            return;
        }
        // Im CC7-Modus regelt der Kanal die Lautstärke, die Velocity bleibt die des Songs.
        let scale = if self.volume.is_some() { 1.0 } else { gain };
        let velocity = ((f32::from(n.velocity) * scale).round() as u8).clamp(1, 127);
        self.sounding[i] = true;
        out(MidiEvent::NoteOn {
            channel: n.channel,
            key: n.key,
            velocity,
        });
    }

    fn note_off(&mut self, i: usize, out: &mut impl FnMut(MidiEvent)) {
        if std::mem::take(&mut self.sounding[i]) {
            let n = self.notes[i];
            out(MidiEvent::NoteOff {
                channel: n.channel,
                key: n.key,
            });
        }
    }
}
