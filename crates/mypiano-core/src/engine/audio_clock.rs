//! `AudioClock`: UI-Seite der Engine (Befehle senden, Anker lesen, Vorhersage).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use rtrb::{Consumer, Producer};

use crate::playback::{Clock, ClockAnchor, Command, CountIn, LoopSpan, count_in};
use crate::practice::WaitPlan;

use super::*;

// ───────────────────────────── AudioClock (UI-Seite) ─────────────────────────────

pub(super) struct ClockSide {
    commands: Producer<(u64, Command)>,
    plans: Producer<Option<Arc<WaitPlan>>>,
    /// Alte Pläne vom Audio-Thread, hier freigegeben.
    trash: Consumer<Arc<WaitPlan>>,
    /// Zuletzt geschickter Warte-Plan.
    plan: Option<Arc<WaitPlan>>,
    published: triple_buffer::Output<Published>,
    /// Nummer des zuletzt gesendeten Befehls.
    pub(super) sent: u64,
    /// Vorhersage für Befehle, die der Audio-Thread noch nicht verarbeitet hat. Ohne sie zeigte
    /// z. B. der Play-Button direkt nach dem Klick noch den alten Zustand (der Audio-Thread
    /// antwortet erst mit dem nächsten Puffer).
    predicted: ClockAnchor,
    /// Eingestellter Loop (für die Vorhersage: greift er nach einem Befehl?).
    loop_span: Option<LoopSpan>,
    /// Vorzähler des letzten `play_counted` und die Umbrüche bis dahin: Pause darin geht an
    /// sein Ende. Nach einem Sprung oder Umbruch gilt er nicht mehr.
    once: Option<(CountIn, u64)>,
}

impl ClockSide {
    /// Der bestätigte Stand des Audio-Threads, oder `None`, solange Befehle unterwegs sind.
    pub(super) fn confirmed(&mut self) -> Option<Published> {
        let p = *self.published.read();
        (p.applied >= self.sent).then_some(p)
    }

    fn anchor(&mut self) -> ClockAnchor {
        if let Some(p) = self.confirmed() {
            self.predicted = p.anchor;
        }
        self.predicted
    }

    /// Umbrüche, die der Audio-Thread bisher gezählt hat.
    fn wraps(&mut self) -> u64 {
        self.published.read().wraps
    }

    /// Der einmalige Vorzähler, wenn er noch gilt.
    fn once(&mut self) -> Option<CountIn> {
        let (c, wraps) = self.once?;
        (self.wraps() == wraps).then_some(c)
    }

    fn position(&mut self, now: f64) -> f64 {
        match self.confirmed() {
            Some(p) => p.position(now),
            None => self.predicted.position(now),
        }
    }
}

/// [`Clock`] mit dem Audio-Thread als Quelle: Befehle gehen über `rtrb` an den
/// [`Engine`], die Position kommt aus dem zuletzt veröffentlichten Anker.
pub struct AudioClock {
    /// Jetzt, in Sekunden auf der Uhr des Streams. Hält auch den Stream am Leben (geteilt mit
    /// dem MIDI-Sende-Thread, der auf derselben Uhr sendet).
    stream_now: StreamNow,
    /// Latenz-Ausgleich (Sekunden, als Bits): Um so viel läuft die Anzeige hinter dem Stream
    /// her. Mit einem externen Gerät klingt eine Note erst um dessen Latenz nach ihrem
    /// Zeitstempel ([[0013-externes-midi-geraet-als-klangquelle]]).
    delay: AtomicU64,
    side: Mutex<ClockSide>,
    /// Fällt mit der Uhr: der MIDI-Sende-Thread (schickt dabei All Notes Off).
    _keep: Option<Box<dyn Send + Sync>>,
}

/// Uhr des Streams (Sekunden).
pub type StreamNow = Arc<dyn Fn() -> f64 + Send + Sync>;

impl AudioClock {
    pub fn new(links: ClockLinks, now: StreamNow) -> AudioClock {
        AudioClock::keeping(links, now, None)
    }

    /// Wie [`AudioClock::new`], hält dazu `keep` am Leben (den MIDI-Sende-Thread).
    pub fn keeping(
        links: ClockLinks,
        now: StreamNow,
        keep: Option<Box<dyn Send + Sync>>,
    ) -> AudioClock {
        AudioClock {
            stream_now: now,
            delay: AtomicU64::new(0f64.to_bits()),
            _keep: keep,
            side: Mutex::new(ClockSide {
                commands: links.commands,
                plans: links.plans,
                trash: links.trash,
                plan: None,
                published: links.published,
                sent: 0,
                predicted: ClockAnchor::START,
                loop_span: None,
                once: None,
            }),
        }
    }

    /// „Jetzt“ der Anzeige: Stream-Zeit minus Latenz-Ausgleich.
    fn now(&self) -> f64 {
        (self.stream_now)() - f64::from_bits(self.delay.load(Ordering::Relaxed))
    }

    /// Die UI-Seite, gesperrt. Gibt dabei alte Warte-Pläne frei, die der Audio-Thread
    /// zurückgeschickt hat (die Display-Clock fragt ~120 Mal pro Sekunde).
    pub(super) fn side(&self) -> std::sync::MutexGuard<'_, ClockSide> {
        let mut side = self.side.lock().unwrap_or_else(|e| e.into_inner());
        while side.trash.pop().is_ok() {}
        side
    }

    fn anchor(&self) -> ClockAnchor {
        self.side().anchor()
    }

    /// Schickt einen Befehl. `make` bekommt den Anker an der **gerade sichtbaren** Position
    /// (Zeit `now`, schon gefaltet) und liefert Befehl und vorhergesagten Anker; so springt
    /// nichts. Ob der Loop danach greift, entscheidet [`ClockAnchor::engage`].
    fn send(&self, make: impl FnOnce(&ClockAnchor, f64) -> (Command, ClockAnchor)) {
        let now = self.now();
        let mut side = self.side();
        // Ohne Grenze: Die veröffentlichte gilt in den linearen Koordinaten des Audio-Threads,
        // nicht an der gefalteten Position, und die Vorhersage gilt nur bis zum nächsten Puffer.
        let base = ClockAnchor {
            pos: side.position(now),
            at: now,
            until: f64::INFINITY,
            ..side.anchor()
        };
        let (command, predicted) = make(&base, now);
        let seq = side.sent + 1;
        match side.commands.push((seq, command)) {
            Ok(()) => {
                match command {
                    Command::SetLoop { span, .. } => side.loop_span = span,
                    Command::PlayCounted(c) => side.once = Some((c, side.wraps())),
                    Command::Seek(_) | Command::Pause(_) => side.once = None,
                    _ => {}
                }
                side.sent += 1;
                side.predicted = predicted.engage(side.loop_span);
            }
            // Nur möglich, wenn der Audio-Thread steht (Gerät weg). Dann bleibt alles stehen.
            Err(_) => {
                eprintln!("Audio: Befehl {command:?} verworfen, Audio-Thread antwortet nicht")
            }
        }
    }

    /// Zuletzt veröffentlichte Werte (Puffergröße, Latenz) für Diagnose und `--sync-test`.
    pub fn stats(&self) -> Published {
        *self.side().published.read()
    }
}

impl Clock for AudioClock {
    fn position(&self) -> f64 {
        let now = self.now();
        self.side().position(now)
    }
    fn is_playing(&self) -> bool {
        self.anchor().playing
    }
    fn speed(&self) -> f64 {
        self.anchor().speed
    }
    fn play(&self) {
        self.send(|a, now| (Command::Play, a.play(now)));
    }
    /// Friert an der sichtbaren Position ein und gibt sie dem Audio-Thread mit; im Vorzähler
    /// an dessen Ende (siehe [`count_in::pause_target`]).
    fn pause(&self) {
        let once = self.side().once();
        self.send(|a, now| {
            let pos = count_in::pause_target(a.pos, once, a.looping);
            (
                Command::Pause(pos),
                ClockAnchor {
                    pos,
                    ..a.pause(now)
                },
            )
        });
    }
    fn play_counted(&self, count_in: CountIn) {
        if self.is_playing() {
            return;
        }
        self.send(|a, now| {
            (
                Command::PlayCounted(count_in),
                a.play_counted(now, &count_in),
            )
        });
    }
    fn loop_passes(&self) -> u64 {
        self.side().wraps()
    }
    fn seek(&self, pos_s: f64) {
        self.send(|a, now| (Command::Seek(pos_s), a.seek(now, pos_s)));
    }
    fn set_speed(&self, speed: f64) {
        self.send(|a, now| (Command::SetSpeed(speed), a.set_speed(now, speed)));
    }
    fn set_loop(&self, span: Option<LoopSpan>) {
        self.send(|a, now| {
            let shown = a.pos;
            (Command::SetLoop { span, shown }, a.rebase(now))
        });
    }
    fn loop_span(&self) -> Option<LoopSpan> {
        self.side().loop_span
    }
    fn is_looping(&self) -> bool {
        self.anchor().looping.is_some()
    }
    /// Ändert den Anker nicht und zählt deshalb nicht als offener Befehl: Er geht mit der
    /// Nummer des letzten Befehls hinaus, die Bestätigung (`applied ≥ sent`) bleibt gültig, und
    /// die Position läuft ohne Umweg über die Vorhersage weiter.
    fn set_voice_gain(&self, voice: usize, gain: f32) {
        self.send_unanchored(Command::SetVoiceGain { voice, gain });
    }
    /// Wie [`Self::set_voice_gain`]: ändert den Anker nicht.
    fn set_output_gain(&self, gain: f32) {
        self.send_unanchored(Command::SetOutputGain(gain));
    }
    /// Wie [`Self::set_voice_gain`]: ändert den Anker nicht selbst. Gibt der Ton einen
    /// Haltepunkt frei, läuft die Position mit dem nächsten veröffentlichten Anker weiter.
    fn note_input(&self, key: u8, velocity: u8, sound: bool) {
        self.send_unanchored(Command::NoteInput {
            key,
            velocity,
            sound,
        });
    }
    fn sustain_input(&self, value: u8, sound: bool) {
        self.send_unanchored(Command::SustainInput { value, sound });
    }
    /// Der Plan geht über einen eigenen Ring an den Audio-Thread (als `Arc`, nicht kopierbar);
    /// den alten schickt er zurück. Ist der Ring voll (der Audio-Thread steht), wird nichts
    /// geändert.
    fn set_wait(&self, plan: Option<Arc<WaitPlan>>) {
        let mut side = self.side();
        match side.plans.push(plan.clone()) {
            Ok(()) => side.plan = plan,
            Err(_) => eprintln!("Audio: Warte-Plan verworfen, Audio-Thread antwortet nicht"),
        }
    }
    fn stalled(&self) -> bool {
        let now = self.now();
        self.side().confirmed().is_some_and(|p| p.stalled(now))
    }
    fn wait_plan(&self) -> Option<Arc<WaitPlan>> {
        self.side().plan.clone()
    }
    /// Ein Sprung der Anzeige um die Änderung (bei laufender Wiedergabe ein paar ms), danach
    /// gilt der neue Ausgleich überall gleich (Anzeige, Pause, Vorhersage).
    fn set_display_delay(&self, delay_s: f64) {
        let d = if delay_s.is_finite() {
            delay_s.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.delay.store(d.to_bits(), Ordering::Relaxed);
    }
    fn display_delay(&self) -> f64 {
        f64::from_bits(self.delay.load(Ordering::Relaxed))
    }
}

impl AudioClock {
    /// Befehl, der den Anker nicht ändert: geht mit der Nummer des letzten Befehls hinaus, die
    /// Bestätigung (`applied ≥ sent`) bleibt gültig.
    fn send_unanchored(&self, command: Command) {
        let mut side = self.side();
        let seq = side.sent;
        if side.commands.push((seq, command)).is_err() {
            eprintln!("Audio: Befehl {command:?} verworfen, Audio-Thread antwortet nicht");
        }
    }
}
