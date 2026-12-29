//! Transport: Sequencer + Play/Pause + Tempo im Audio-Callback, `Command`s und der `Synth`-Port.

use std::sync::Arc;

use crate::practice::{self, WaitPlan, Waiter};

use super::*;

/// Befehle UI → Audio-Thread (über den `rtrb`-Ringpuffer).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Command {
    Play,
    /// Play mit Vorzähler: ab dessen Beginn, bis zu seinem Ende stumm mit Klicks (siehe
    /// [`CountIn`]). Nur aus der Pause.
    PlayCounted(CountIn),
    /// Anhalten an dieser Song-Position: der Stelle, die die UI beim Klick gerade zeigt. Der
    /// Sequencer ist dem Gehörten um Latenz + Puffer voraus; ohne die Position spränge die Roll
    /// beim Anhalten nach vorn.
    Pause(f64),
    /// Song-Sekunden.
    Seek(f64),
    /// Übe-Tempo, 1.0 = Original.
    SetSpeed(f64),
    /// Loop A–B oder keiner, und die Position, die die UI dabei zeigt (entscheidet, ob er
    /// greift), siehe [`Sequencer::set_loop`]. Ändert den Anker (neuer Abschnitt).
    SetLoop {
        span: Option<LoopSpan>,
        shown: f64,
    },
    /// Lautstärke einer Stimme (0 = stumm), siehe [`Sequencer::set_voice_gain`]. Ändert den
    /// Anker nicht.
    SetVoiceGain {
        voice: usize,
        gain: f32,
    },
    /// Gain am Ausgang des eingebauten Klangs (Lautstärke-Ausgleich der SoundFont, linear, 1 =
    /// unverändert). Nur für die Master-Stufe der `Engine`, gleitet dort kurz; ändert den Anker
    /// nicht.
    SetOutputGain(f32),
    /// Ein Ton vom MIDI-Keyboard (`velocity` 0 = losgelassen). Zählt für den Warte-Modus; die
    /// `Engine` spielt ihn mit `sound` über einen eigenen Synth. Ändert den Anker nicht direkt
    /// (gibt er einen Haltepunkt frei, kommt das mit dem nächsten Puffer).
    NoteInput {
        key: u8,
        velocity: u8,
        sound: bool,
    },
    /// Haltepedal vom MIDI-Keyboard (CC64). Nur für den eigenen Synth der `Engine` (Treten mit
    /// `sound`, Lösen immer), die Wiedergabe berührt es nicht.
    SustainInput {
        value: u8,
        sound: bool,
    },
}

/// Ein Klangerzeuger: nimmt MIDI-Events und rendert Stereo-Samples.
pub trait Synth {
    /// Ein neuer Audio-Puffer beginnt; sein erstes Sample ist zur Stream-Zeit `at_s` zu hören.
    /// Für ein externes Gerät (Zeitstempel der Ereignisse, `midi_out::OutSink`), der interne
    /// Synth braucht es nicht.
    fn begin_buffer(&mut self, _at_s: f64, _sample_rate: f64) {}
    fn midi(&mut self, event: MidiEvent);
    /// Füllt `left` und `right` (gleich lang) mit den nächsten Samples.
    fn render(&mut self, left: &mut [f32], right: &mut [f32]);
}

/// Granularität, in der Events und Samples abwechseln: Events werden auf 64 Samples genau
/// (bei 48 kHz 1,3 ms) eingeplant. Gleich der Blockgröße von rustysynth.
pub const EVENT_BLOCK: usize = 64;

/// Sequencer + Play/Pause + Tempo. Die Song-Position wächst nur mit gerenderten Samples:
/// `song_dt = frames / sample_rate × speed`. Das Tempo ändert also nur, wie schnell der
/// Sequencer läuft; die Tonhöhe bleibt, weil der Synth die Noten neu spielt.
///
/// Neben der Sequencer-Position zählt er eine **lineare** Position: ab jedem Play, Seek, Pause
/// oder Loop-Wechsel gleich der Sequencer-Position, danach ohne Loop-Umbruch weitergezählt. Der
/// Audio-Thread veröffentlicht sie im Anker; gefaltet mit dem aktiven Loop ergibt sie die
/// Sequencer-Position, und die Extrapolation der Anzeige bleibt über den Umbruch stetig.
///
/// **Warte-Modus:** Mit einem Plan hält er vor jedem Haltepunkt, der nicht frei ist: Der
/// Render-Block endet genau dort, klingende Noten bekommen ein NoteOff, die Position steht. Ist
/// er frei ([`Command::NoteInput`]), werden gehaltene Noten neu angeschlagen, und es geht weiter.
pub struct Transport {
    seq: Sequencer,
    playing: bool,
    speed: f64,
    linear: f64,
    /// Lineare Position des letzten Play/Seek oder Haltepunkts: Davor ist nichts mehr zu hören.
    floor: f64,
    waiter: Waiter,
    /// Steht gerade an einem Haltepunkt (Noten sind losgelassen).
    holding: bool,
}

impl Transport {
    pub fn new(seq: Sequencer) -> Transport {
        Transport {
            seq,
            playing: false,
            speed: 1.0,
            linear: 0.0,
            floor: 0.0,
            waiter: Waiter::default(),
            holding: false,
        }
    }

    /// Warte-Plan setzen (`None` = aus). Gibt den alten zurück: Im Audio-Thread darf er nicht
    /// fallen gelassen werden (siehe `engine::Engine`).
    pub fn set_wait_plan(&mut self, plan: Option<Arc<WaitPlan>>) -> Option<Arc<WaitPlan>> {
        let pos = self.seq.position();
        self.waiter.set_plan(plan, pos)
    }

    #[cfg(test)]
    pub fn waiter_plan(&self) -> Option<&Arc<WaitPlan>> {
        self.waiter.plan()
    }

    /// Steht an einem Haltepunkt.
    #[cfg(test)]
    pub fn is_holding(&self) -> bool {
        self.holding
    }

    /// Weiter als bis zu dieser linearen Position kommt die Wiedergabe nicht, solange der
    /// nächste Haltepunkt nicht frei ist (∞ = keiner). Für den Anker (`ClockAnchor::until`).
    pub fn until_linear(&self) -> f64 {
        self.linear
            + hold_distance(
                self.seq.unfolded_position(),
                self.seq.engaged_loop(),
                &self.waiter,
            )
    }

    fn window(&self) -> f64 {
        practice::window(self.speed)
    }

    #[cfg(test)]
    pub fn position(&self) -> f64 {
        self.seq.position()
    }
    /// Lineare Position (siehe oben).
    pub fn linear(&self) -> f64 {
        self.linear
    }
    /// Lineare Position des letzten Play/Seek.
    pub fn floor(&self) -> f64 {
        self.floor
    }
    /// Der Loop, wenn er gerade greift.
    pub fn engaged_loop(&self) -> Option<LoopSpan> {
        self.seq.engaged_loop()
    }
    pub fn is_playing(&self) -> bool {
        self.playing
    }
    pub fn speed(&self) -> f64 {
        self.speed
    }
    /// Loop-Umbrüche bisher (siehe [`Clock::loop_passes`]).
    pub fn wraps(&self) -> u64 {
        self.seq.wraps()
    }
    #[cfg(test)]
    pub fn sequencer(&self) -> &Sequencer {
        &self.seq
    }

    pub fn apply(&mut self, command: Command, synth: &mut impl Synth) {
        let out = &mut |e| synth.midi(e);
        match command {
            Command::Play if !self.playing => {
                // Was an der Position klingt, neu anschlagen (wurde bei Pause losgelassen).
                let pos = self.seq.position();
                self.seq.seek(pos, out);
                self.playing = true;
                self.restart_linear();
            }
            Command::Pause(pos) if self.playing => {
                self.seq.release_all(out);
                out(MidiEvent::AllNotesOff);
                self.seq.set_position(pos);
                self.playing = false;
                self.holding = false;
                self.waiter.seek(self.seq.position());
                self.restart_linear();
            }
            Command::PlayCounted(count_in) if !self.playing => {
                self.seq.seek_counted(count_in, out);
                self.playing = true;
                self.holding = false;
                // Der Warte-Modus beginnt erst nach dem Vorlauf.
                self.waiter.seek(self.seq.wait_from());
                self.restart_linear();
            }
            Command::Play | Command::PlayCounted(_) | Command::Pause(_) => {}
            Command::Seek(pos) => {
                if self.playing {
                    self.seq.seek(pos, out);
                } else {
                    // Pausiert soll nichts klingen; der Zustand (Instrumente) ist aber gesetzt.
                    // Play schlägt später an, was an der Position gehalten wird.
                    self.seq.seek_silent(pos, out);
                }
                self.holding = false;
                self.waiter.seek(self.seq.position());
                self.restart_linear();
            }
            Command::SetLoop { span, shown } => {
                self.seq.set_loop(span, shown, out);
                // Kann umgebrochen haben; Angeschlagenes für den nächsten Haltepunkt verfällt.
                self.waiter.seek(self.seq.wait_from());
                // Neuer Abschnitt: linear = Sequencer-Position, ungefaltet (liegt sie schon
                // hinter B, faltet die Anzeige erst, wenn das Gehörte B erreicht), `floor` um
                // dieselbe Differenz mit (er begrenzt nur die Extrapolation nach Play/Seek).
                let pos = self.seq.unfolded_position();
                self.floor -= self.linear - pos;
                self.linear = pos;
            }
            Command::SetSpeed(speed) => {
                if speed.is_finite() {
                    self.speed = speed.clamp(0.05, 4.0);
                }
            }
            Command::SetVoiceGain { voice, gain } => self.seq.set_voice_gain(voice, gain, out),
            Command::SustainInput { .. } | Command::SetOutputGain(_) => {}
            Command::NoteInput { key, velocity, .. } => {
                if velocity > 0 {
                    let (pos, window) = (self.seq.position(), self.window());
                    self.waiter.press(key, pos, window);
                }
            }
        }
    }

    fn restart_linear(&mut self) {
        self.linear = self.seq.position();
        self.floor = self.linear;
    }

    /// Rendert `left.len()` Frames (in Häppchen zu [`EVENT_BLOCK`]) und rückt die Position
    /// entsprechend vor. Pausiert klingt nur nach, was noch ausschwingt. Mit aktivem Loop endet
    /// ein Häppchen spätestens an B, damit der Umbruch auf das Sample genau kommt. Im
    /// Warte-Modus endet es am nächsten Haltepunkt, der nicht frei ist, und steht dort.
    pub fn render(
        &mut self,
        sample_rate: f64,
        synth: &mut impl Synth,
        left: &mut [f32],
        right: &mut [f32],
    ) {
        let mut done = 0;
        while done < left.len() {
            let mut n = EVENT_BLOCK.min(left.len() - done);
            if self.playing && !self.step(sample_rate, &mut n, synth) {
                // Hält (Häppchen klingt nur aus) oder ist ohne Samples auf eine Grenze gerückt.
                if n == 0 {
                    continue;
                }
            }
            synth.render(&mut left[done..done + n], &mut right[done..done + n]);
            done += n;
        }
    }

    /// Ein Häppchen weiter, höchstens `n` Samples (wird gekürzt). `false`, wenn die Position
    /// dabei steht: Halten am Haltepunkt (Häppchen rendert nur den Ausklang) oder `n = 0` (auf
    /// eine Grenze gerückt, die näher als ein Sample lag, ohne Samples zu rendern).
    fn step(&mut self, sample_rate: f64, n: &mut usize, synth: &mut impl Synth) -> bool {
        let out = &mut |e| synth.midi(e);
        let step = self.speed / sample_rate;
        let waiting = self.waiter.is_active();
        if waiting && self.seq.wrap_if_due(out) {
            self.waiter.seek(self.seq.wait_from());
        }
        let pos = self.seq.unfolded_position();
        let looping = self.seq.engaged_loop();
        // Haltepunkt in diesem Durchlauf (vor B)?
        let barrier = self
            .waiter
            .barrier()
            .filter(|&b| looping.is_none_or(|l| b < l.end));
        if let Some(b) = barrier {
            let room = b - pos;
            if room <= 0.0 {
                if !self.holding {
                    self.seq.release_all(out);
                    out(MidiEvent::AllNotesOff);
                    self.holding = true;
                }
                // Die Anzeige extrapoliert vom Anker auch rückwärts (die Latenz ist länger als
                // ein Puffer). Während des Haltens und direkt danach ist aber der Haltepunkt zu
                // hören, nicht eine Stelle davor.
                self.floor = self.linear;
                return false;
            }
            if self.holding {
                self.holding = false;
                self.seq.restrike_held(out);
            }
            let to_gate = (room / step).floor();
            if to_gate < 1.0 {
                // Näher als ein Sample: genau bis davor, gehalten wird im nächsten Häppchen.
                self.seq.advance_to(b, out);
                self.linear += room;
                self.waiter.advance_to(b, self.window());
                *n = 0;
                return false;
            }
            if to_gate < *n as f64 {
                *n = to_gate as usize;
            }
        } else if self.holding {
            self.holding = false;
            self.seq.restrike_held(out);
        }
        if let Some(l) = looping {
            // Ganze Samples bis B (mindestens 1: liegt B näher als ein Sample, bricht dieses
            // Häppchen um, weniger als ein Sample zu früh).
            let to_end = ((l.end - pos) / step).floor();
            if to_end < 1.0 && waiting {
                // Im Warte-Modus nicht über B hinaus: Ein Haltepunkt auf A darf beim Umbruch
                // nicht angeschlagen werden. Genau bis B, umgebrochen wird im nächsten.
                self.seq.advance_to(l.end, out);
                self.linear += l.end - pos;
                self.waiter.advance_to(l.end, self.window());
                *n = 0;
                return false;
            }
            if to_end < *n as f64 {
                *n = (to_end as usize).max(1);
            }
        }
        let song_dt = *n as f64 * step;
        let before = self.seq.position();
        self.seq.advance(song_dt, out);
        self.linear += song_dt;
        if waiting {
            let after = self.seq.position();
            if let Some(l) = looping
                && after < before
            {
                self.waiter.seek(l.start);
            }
            self.waiter.advance_to(after, self.window());
        }
        true
    }
}
