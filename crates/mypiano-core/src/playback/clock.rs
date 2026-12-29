//! Der Port `Clock` und seine Wertetypen: Loop, Anker, Abstand zum Haltepunkt.

use std::sync::Arc;

use crate::practice::{WaitPlan, Waiter};

use super::CountIn;

/// Gemeinsame Sicht auf eine Wiedergabe-Uhr. Alle Methoden nehmen `&self`, damit UI-Thread und
/// Display-Clock-Thread dieselbe Uhr über ein `Arc` teilen können.
pub trait Clock: Send + Sync {
    /// Aktuelle Song-Position in Sekunden.
    fn position(&self) -> f64;
    fn is_playing(&self) -> bool;
    fn speed(&self) -> f64;
    fn play(&self);
    fn pause(&self);
    /// Springt zu `pos_s` (Song-Sekunden); Play/Pause bleibt, wie es ist.
    fn seek(&self, pos_s: f64);
    /// Übe-Tempo, 1.0 = Originaltempo.
    fn set_speed(&self, speed: f64);
    /// Lautstärke einer Stimme (0 = stumm, 1 = original). Nur mit Ton wirksam, ohne Ton
    /// (Wanduhr, virtuelle Uhr) gibt es nichts zu regeln.
    fn set_voice_gain(&self, _voice: usize, _gain: f32) {}
    /// Gain am Ausgang (Lautstärke-Ausgleich der SoundFont, linear). Nur beim eingebauten Klang
    /// wirksam, sonst nichts zu regeln.
    fn set_output_gain(&self, _gain: f32) {}
    /// Loop A–B (oder keiner). Greift, wenn die Position vor B liegt (siehe [`LoopSpan`]).
    fn set_loop(&self, span: Option<LoopSpan>);
    /// Der eingestellte Loop, ob gerade aktiv oder nicht.
    fn loop_span(&self) -> Option<LoopSpan>;
    /// Ein Loop ist aktiv: Die Position bricht an seinem Ende um (also kein Songende).
    fn is_looping(&self) -> bool;
    /// Warte-Modus: Haltepunkte (`None` = aus). Ab jetzt hält die Uhr vor jedem, bis seine
    /// Tasten angeschlagen sind ([`Clock::note_input`]).
    fn set_wait(&self, plan: Option<Arc<WaitPlan>>);
    /// Der eingestellte Plan (für [`SwitchClock::switch_to`]).
    fn wait_plan(&self) -> Option<Arc<WaitPlan>>;
    /// Ein Ton vom MIDI-Keyboard (`velocity` 0 = losgelassen). `sound`: über die App spielen
    /// (nur mit Ton wirksam). Zählt für den Warte-Modus.
    fn note_input(&self, key: u8, velocity: u8, sound: bool);
    /// Haltepedal vom MIDI-Keyboard (CC64, ab 64 getreten). `sound`: über die App spielen; nur
    /// mit Ton wirksam, zählt nicht für den Warte-Modus.
    fn sustain_input(&self, _value: u8, _sound: bool) {}
    /// Play mit Vorzähler: Position auf `count_in.start` (darf negativ sein), dort sind die
    /// Song-Noten stumm und es klickt, ab `count_in.end` geht es normal weiter (siehe
    /// [`CountIn`]). Der Warte-Modus beginnt erst danach.
    fn play_counted(&self, count_in: CountIn);
    /// Loop-Umbrüche seit Start der Uhr (monoton): ein abgeschlossener Durchlauf je Umbruch.
    fn loop_passes(&self) -> u64;
    /// Latenz-Ausgleich für ein externes Gerät: Die Anzeige läuft um so viele Sekunden hinter
    /// der Uhr her. Nur die Audio-Uhr kennt ihn.
    fn set_display_delay(&self, _delay_s: f64) {}
    fn display_delay(&self) -> f64 {
        0.0
    }
    /// Steht der Ton, obwohl die Uhr spielt (seit [`STALL_S`] kein neuer Puffer: Unterbrechung
    /// durch Anruf oder Siri, Stream ausgefallen)? Nur die Audio-Uhr kann das.
    fn stalled(&self) -> bool {
        false
    }

    fn toggle(&self) {
        if self.is_playing() {
            self.pause()
        } else {
            self.play()
        }
    }
}

/// So lange (Sekunden) nach dem Zeitpunkt, an dem das erste Sample des letzten Puffers zu
/// hören war, gilt ein spielender Stream ohne neuen Puffer als stehend: deutlich mehr als ein
/// Puffer (höchstens ~93 ms bei 4096 Frames und 44,1 kHz), damit kurze Aussetzer nicht zählen.
pub const STALL_S: f64 = 0.25;

/// Kürzester Loop (Song-Sekunden). Kürzere Bereiche gelten nicht als Loop.
pub const MIN_LOOP_S: f64 = 0.05;

/// Loop A–B in Song-Sekunden, `end > start`.
///
/// **Aktiv** ist ein Loop, wenn die Position beim Beginn eines Abschnitts (Play, Seek, Pause,
/// Loop setzen) vor `end` lag; dann bricht sie an `end` auf `start` um. Wer hinter `end`
/// springt, spielt normal weiter. Sequencer, Audio-Anker und die UI-Uhren wenden dieselbe
/// Regel an, damit Ton und Bild zusammenbleiben.
///
/// Mit `count_in` (Vorzähler vor jedem Durchlauf, endet auf `start`) bricht er auf dessen
/// Beginn um ([`Self::wrap_start`], kann negativ sein); der Vorlauf ist dann stumm und klickt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LoopSpan {
    pub start: f64,
    pub end: f64,
    pub count_in: Option<CountIn>,
}

impl LoopSpan {
    /// `None`, wenn der Bereich kürzer als [`MIN_LOOP_S`] oder nicht endlich ist.
    pub fn new(start: f64, end: f64) -> Option<LoopSpan> {
        let start = start.max(0.0);
        (start.is_finite() && end.is_finite() && end - start >= MIN_LOOP_S).then_some(LoopSpan {
            start,
            end,
            count_in: None,
        })
    }

    /// Derselbe Loop mit (oder ohne) Vorzähler vor jedem Durchlauf; er wird auf `start`
    /// verschoben, falls er woanders endet.
    pub fn with_count_in(self, count_in: Option<CountIn>) -> LoopSpan {
        LoopSpan {
            count_in: count_in.map(|c| c.moved_to(self.start)),
            ..self
        }
    }

    /// A–B ohne Vorzähler (so steht er in der App und in der Bibliothek).
    pub fn plain(self) -> LoopSpan {
        self.with_count_in(None)
    }

    /// Länge A–B.
    pub fn len(&self) -> f64 {
        self.end - self.start
    }

    /// Wohin der Umbruch an B springt: A, mit Vorzähler dessen Beginn.
    pub fn wrap_start(&self) -> f64 {
        self.count_in.map_or(self.start, |c| c.start)
    }

    /// Länge eines Durchlaufs (mit Vorzähler).
    pub fn period(&self) -> f64 {
        self.end - self.wrap_start()
    }

    /// Lineare (ungefaltete) Position → Position im Song: unverändert vor `end`, danach
    /// periodisch in `[wrap_start, end)`.
    pub fn fold(&self, x: f64) -> f64 {
        if x < self.end {
            x
        } else {
            self.wrap_start() + (x - self.end).rem_euclid(self.period())
        }
    }

    /// Umbrüche zwischen der linearen Position `from` (vor `end`) und `to`.
    pub fn wraps_between(&self, from: f64, to: f64) -> u64 {
        if from >= self.end || to < self.end {
            return 0;
        }
        1 + ((to - self.end) / self.period()).floor() as u64
    }

    pub fn contains(&self, x: f64) -> bool {
        (self.start..self.end).contains(&x)
    }

    /// Der Loop greift für einen Abschnitt, der bei `pos` beginnt.
    pub fn engages_at(span: Option<LoopSpan>, pos: f64) -> Option<LoopSpan> {
        span.filter(|l| pos < l.end)
    }
}

/// Bezugspunkt: Bei Uhrzeit `at` war die Position `pos`; seitdem läuft sie mit `speed`,
/// falls `playing`. Jede Zustandsänderung setzt einen neuen Anker, so gibt es keine Sprünge.
/// Auch das Format, in dem der Audio-Thread seine Position veröffentlicht; dort ist `pos`
/// **linear** (ohne Loop-Umbruch gezählt), hier auf der UI-Seite schon gefaltet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClockAnchor {
    pub pos: f64,
    pub at: f64,
    pub speed: f64,
    pub playing: bool,
    /// Aktiver Loop: Die Position wird mit [`LoopSpan::fold`] gefaltet.
    pub looping: Option<LoopSpan>,
    /// Warte-Modus: Weiter als bis hierher (in denselben Koordinaten wie `pos`, vor dem Falten)
    /// läuft die Position nicht, der nächste Haltepunkt. ∞ = keiner.
    pub until: f64,
}

impl ClockAnchor {
    pub const START: ClockAnchor = ClockAnchor {
        pos: 0.0,
        at: 0.0,
        speed: 1.0,
        playing: false,
        looping: None,
        until: f64::INFINITY,
    };

    pub fn position(&self, now: f64) -> f64 {
        self.fold(self.linear(now))
    }

    /// Ungefaltete Position bei `now`, höchstens `until`.
    pub fn linear(&self, now: f64) -> f64 {
        let linear = if self.playing {
            self.pos + (now - self.at).max(0.0) * self.speed
        } else {
            self.pos
        };
        linear.min(self.until)
    }

    /// Lineare Position → Song-Position mit dem aktiven Loop.
    pub fn fold(&self, linear: f64) -> f64 {
        self.looping.map_or(linear, |l| l.fold(linear))
    }

    /// Derselbe Anker mit dem Loop `span`, aktiv nur, wenn `pos` vor dessen Ende liegt. Nach
    /// jeder Änderung aufrufen (`pos` ist dann schon gefaltet).
    pub fn engage(&self, span: Option<LoopSpan>) -> ClockAnchor {
        ClockAnchor {
            looping: LoopSpan::engages_at(span, self.pos),
            ..*self
        }
    }

    /// Neuer Anker bei `now`, der an der aktuellen Position weiterläuft.
    pub fn rebase(&self, now: f64) -> ClockAnchor {
        ClockAnchor {
            pos: self.position(now),
            at: now,
            ..*self
        }
    }

    pub fn play(&self, now: f64) -> ClockAnchor {
        ClockAnchor {
            playing: true,
            ..self.rebase(now)
        }
    }

    pub fn pause(&self, now: f64) -> ClockAnchor {
        ClockAnchor {
            playing: false,
            ..self.rebase(now)
        }
    }

    pub fn seek(&self, now: f64, pos: f64) -> ClockAnchor {
        ClockAnchor {
            pos: pos.max(0.0),
            at: now,
            ..*self
        }
    }

    /// Play mit Vorzähler: ab dessen Beginn (darf negativ sein).
    pub fn play_counted(&self, now: f64, count_in: &CountIn) -> ClockAnchor {
        ClockAnchor {
            pos: count_in.start,
            at: now,
            playing: true,
            ..*self
        }
    }

    /// Loop-Umbrüche zwischen dem Anker und `now` (`pos` ist hier schon gefaltet).
    pub fn wraps(&self, now: f64) -> u64 {
        self.looping
            .map_or(0, |l| l.wraps_between(self.pos, self.linear(now)))
    }

    pub fn set_speed(&self, now: f64, speed: f64) -> ClockAnchor {
        ClockAnchor {
            speed: speed.max(0.0),
            ..self.rebase(now)
        }
    }
}

/// Song-Sekunden von `pos` bis zur nächsten Stelle, an der der Warte-Modus hält, über einen
/// aktiven Loop hinweg (nach dem Umbruch ist nichts angeschlagen, es hält am ersten Haltepunkt in
/// [A, B)). `pos` darf auf oder hinter B liegen (Umbruch steht an). ∞ = hält nirgends.
pub fn hold_distance(pos: f64, looping: Option<LoopSpan>, waiter: &Waiter) -> f64 {
    if !waiter.is_active() {
        return f64::INFINITY;
    }
    // Nach dem Umbruch zählen nur Haltepunkte ab A (nicht im Vorzähler davor), gesprungen
    // wird aber auf `wrap_start`.
    let after_wrap = |l: LoopSpan| waiter.first_gate_in(l.start, l.end);
    let d = match looping {
        Some(l) if pos >= l.end => {
            after_wrap(l).map_or(f64::INFINITY, |g| g - l.wrap_start() - (pos - l.end))
        }
        Some(l) => match waiter.barrier() {
            Some(b) if b < l.end => b - pos,
            _ => after_wrap(l).map_or(f64::INFINITY, |g| (l.end - pos) + (g - l.wrap_start())),
        },
        None => waiter.barrier().map_or(f64::INFINITY, |b| b - pos),
    };
    d.max(0.0)
}
