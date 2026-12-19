//! Warte-Modus und Feedback fürs Üben mit MIDI-Keyboard, reines Rust ohne Rune, Audio und
//! Gerät (siehe [[0012-midi-keyboard-und-warte-modus]]).
//!
//! - [`WaitPlan`]: Haltepunkte = Notenbeginne der sichtbaren Stimmen, Akkorde (Beginne innerhalb
//!   von [`CHORD_S`]) zusammengefasst.
//! - [`Waiter`]: Welche Tasten des nächsten Haltepunkts sind schon angeschlagen, und wo muss die
//!   Wiedergabe halten? Benutzt vom `Transport` (Audio-Thread, sample-genau) und von den
//!   Anker-Uhren (ohne Ton, headless).
//! - [`judge`]: Ist ein Anschlag richtig (grün) oder falsch (rot)?
//!
//! Alle Zeiten in Song-Sekunden. Fenster in Echtzeit ([`TOLERANCE_S`]) rechnet der Aufrufer mit
//! dem Tempo um ([`window`]).

use std::sync::Arc;

/// Beginne innerhalb dieser Spanne (Song-Sekunden, ab dem ersten) bilden einen Akkord: ein
/// Haltepunkt, alle Tasten müssen gedrückt sein.
pub const CHORD_S: f64 = 0.05;

/// So früh (Echtzeit-Sekunden) vor einem Haltepunkt zählt ein Anschlag schon für ihn, und so weit
/// daneben gilt ein Anschlag als richtig.
pub const TOLERANCE_S: f64 = 0.25;

/// [`TOLERANCE_S`] in Song-Sekunden beim Tempo `speed` (1 = Original). Bei halbem Tempo vergeht
/// in 0,25 s Echtzeit nur 0,125 s Song.
pub fn window(speed: f64) -> f64 {
    TOLERANCE_S * speed.max(0.0)
}

/// Eine Menge von MIDI-Tasten (0–127) als Bitmaske.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeySet(u128);

impl KeySet {
    pub const EMPTY: KeySet = KeySet(0);

    pub fn of(keys: impl IntoIterator<Item = u8>) -> KeySet {
        keys.into_iter().fold(KeySet::EMPTY, |s, k| s.with(k))
    }

    fn bit(key: u8) -> u128 {
        1u128 << (key & 0x7f)
    }

    pub fn with(self, key: u8) -> KeySet {
        KeySet(self.0 | KeySet::bit(key))
    }

    pub fn without(self, key: u8) -> KeySet {
        KeySet(self.0 & !KeySet::bit(key))
    }

    pub fn contains(self, key: u8) -> bool {
        self.0 & KeySet::bit(key) != 0
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Alle Tasten von `other` sind enthalten.
    pub fn covers(self, other: KeySet) -> bool {
        other.0 & !self.0 == 0
    }

    pub fn intersect(self, other: KeySet) -> KeySet {
        KeySet(self.0 & other.0)
    }

    pub fn minus(self, other: KeySet) -> KeySet {
        KeySet(self.0 & !other.0)
    }

    pub fn len(self) -> u32 {
        self.0.count_ones()
    }

    /// Tasten aufsteigend.
    pub fn iter(self) -> impl Iterator<Item = u8> {
        (0u8..128).filter(move |&k| self.contains(k))
    }
}

/// Ein Haltepunkt: Hier beginnen Noten der sichtbaren Stimmen (`time` = der erste Beginn der
/// Gruppe), `keys` müssen alle angeschlagen sein.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gate {
    pub time: f64,
    pub keys: KeySet,
}

/// Alle Haltepunkte eines Songs für die sichtbaren Stimmen, nach Zeit sortiert. Wird im UI-Thread
/// gebaut und als `Arc` an die Uhr gegeben.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WaitPlan {
    pub gates: Vec<Gate>,
}

impl WaitPlan {
    /// `notes`: (Beginn, Taste) der Noten, auf die gewartet wird (Reihenfolge egal). Beginne
    /// innerhalb von [`CHORD_S`] nach dem ersten einer Gruppe gehören zu ihr; eine Note genau
    /// [`CHORD_S`] danach beginnt eine neue Gruppe.
    pub fn build(notes: impl IntoIterator<Item = (f64, u8)>) -> WaitPlan {
        let mut notes: Vec<(f64, u8)> = notes.into_iter().filter(|n| n.0.is_finite()).collect();
        notes.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut gates: Vec<Gate> = Vec::new();
        for (start, key) in notes {
            match gates.last_mut() {
                Some(g) if start - g.time < CHORD_S => g.keys = g.keys.with(key),
                _ => gates.push(Gate {
                    time: start,
                    keys: KeySet::of([key]),
                }),
            }
        }
        WaitPlan { gates }
    }

    /// Index des ersten Haltepunkts mit `time ≥ pos`.
    pub fn first_from(&self, pos: f64) -> usize {
        self.gates.partition_point(|g| g.time < pos)
    }

    pub fn is_empty(&self) -> bool {
        self.gates.is_empty()
    }
}

/// Freigabe der Haltepunkte: merkt sich, welche Tasten für den nächsten schon angeschlagen sind.
///
/// Regeln (siehe [[0012-midi-keyboard-und-warte-modus]]):
/// - Ein Haltepunkt ist frei, wenn jede seiner Tasten einmal angeschlagen wurde, in beliebiger
///   Reihenfolge. Falsche Tasten zählen nicht und schaden nicht.
/// - Ein Anschlag zählt erst ab `window` vor dem Haltepunkt (zu früh = ignoriert).
/// - Was im Fenster angeschlagen wurde, aber nicht zum nächsten Haltepunkt gehört, wird beim
///   Passieren für den übernächsten mitgenommen (schnelle Folgen).
/// - Eine Taste zählt nur für einen Haltepunkt: Wiederholte Töne müssen neu angeschlagen werden.
///
/// Echtzeitsicher: keine Allokation (der Plan ist ein geteiltes `Arc`).
#[derive(Debug, Clone, Default)]
pub struct Waiter {
    plan: Option<Arc<WaitPlan>>,
    /// Nächster Haltepunkt (Index in `plan.gates`), noch nicht passiert.
    next: usize,
    /// Für `gates[next]` angeschlagene Tasten.
    pressed: KeySet,
    /// Im Fenster angeschlagen, aber nicht in `gates[next]`: zählt vielleicht für den nächsten.
    extra: KeySet,
}

impl Waiter {
    /// Neuer Plan (`None` = Warte-Modus aus), ab `pos`. Gibt den alten zurück (im Audio-Thread
    /// darf er nicht fallen gelassen werden).
    pub fn set_plan(&mut self, plan: Option<Arc<WaitPlan>>, pos: f64) -> Option<Arc<WaitPlan>> {
        let old = std::mem::replace(&mut self.plan, plan);
        self.seek(pos);
        old
    }

    pub fn plan(&self) -> Option<&Arc<WaitPlan>> {
        self.plan.as_ref()
    }

    pub fn is_active(&self) -> bool {
        self.plan.is_some()
    }

    fn gates(&self) -> &[Gate] {
        self.plan.as_deref().map_or(&[], |p| &p.gates)
    }

    /// Sprung (Seek, Pause, Loop-Umbruch): Der nächste Haltepunkt ist der erste mit
    /// `time ≥ pos`, nichts ist angeschlagen.
    pub fn seek(&mut self, pos: f64) {
        self.next = self.plan.as_deref().map_or(0, |p| p.first_from(pos));
        self.pressed = KeySet::EMPTY;
        self.extra = KeySet::EMPTY;
    }

    /// Der nächste Haltepunkt, falls es einen gibt.
    pub fn next_gate(&self) -> Option<Gate> {
        self.gates().get(self.next).copied()
    }

    /// Ist der nächste Haltepunkt schon frei?
    pub fn next_is_free(&self) -> bool {
        self.next_gate()
            .is_some_and(|g| self.pressed.covers(g.keys))
    }

    /// Anschlag (NoteOn) von `key` an der Position `pos`. `window` in Song-Sekunden
    /// ([`window`]). Gibt `true` zurück, wenn er für den nächsten Haltepunkt zählt.
    pub fn press(&mut self, key: u8, pos: f64, window: f64) -> bool {
        let Some(gate) = self.next_gate() else {
            return false;
        };
        if gate.time - pos > window {
            return false;
        }
        if gate.keys.contains(key) && !self.pressed.contains(key) {
            self.pressed = self.pressed.with(key);
            true
        } else {
            self.extra = self.extra.with(key);
            false
        }
    }

    /// Wo die Wiedergabe als Nächstes halten muss: der erste Haltepunkt, der nicht frei ist
    /// (`None` = nirgends mehr). Ist der nächste schon frei, ist es der danach. Ob dieser durch
    /// den Übertrag beim Passieren frei wird, steht erst dann fest; bis dahin gilt er als
    /// Grenze.
    pub fn barrier(&self) -> Option<f64> {
        let gates = self.gates();
        let i = if self.next_is_free() {
            self.next + 1
        } else {
            self.next
        };
        gates.get(i).map(|g| g.time)
    }

    /// Die Position ist bis `pos` vorgerückt: Haltepunkte mit `time < pos` sind passiert (der
    /// Aufrufer hat an jedem nicht freien gehalten). Der Übertrag geht auf den neuen nächsten
    /// über, wenn er im Fenster liegt.
    pub fn advance_to(&mut self, pos: f64, window: f64) {
        while let Some(gate) = self.next_gate() {
            if gate.time >= pos {
                break;
            }
            self.next += 1;
            let carried = self.extra;
            self.pressed = KeySet::EMPTY;
            self.extra = KeySet::EMPTY;
            if let Some(next) = self.next_gate()
                && next.time - pos <= window
            {
                self.pressed = carried.intersect(next.keys);
                self.extra = carried.minus(next.keys);
            }
        }
    }

    /// Erster Haltepunkt mit `time ≥ from` und `time < before` (für die Anzeige über einen
    /// Loop-Umbruch hinweg: nach dem Umbruch ist nichts angeschlagen).
    pub fn first_gate_in(&self, from: f64, before: f64) -> Option<f64> {
        let gates = self.gates();
        let i = self.plan.as_deref().map_or(0, |p| p.first_from(from));
        gates.get(i).map(|g| g.time).filter(|&t| t < before)
    }
}

/// Feedback für einen Anschlag von `key` an der Position `pos`: richtig, wenn eine der Noten
/// (`notes`: (Beginn, Taste), nach Beginn sortiert) auf dieser Taste höchstens `window`
/// (Song-Sekunden) davor oder danach beginnt.
pub fn judge(notes: &[(f64, u8)], pos: f64, key: u8, window: f64) -> bool {
    let from = notes.partition_point(|n| n.0 < pos - window);
    notes[from..]
        .iter()
        .take_while(|n| n.0 <= pos + window)
        .any(|n| n.1 == key)
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: f64 = 0.25;

    fn plan(notes: &[(f64, u8)]) -> Arc<WaitPlan> {
        Arc::new(WaitPlan::build(notes.iter().copied()))
    }

    fn waiter(notes: &[(f64, u8)]) -> Waiter {
        let mut w = Waiter::default();
        w.set_plan(Some(plan(notes)), 0.0);
        w
    }

    #[test]
    fn key_sets() {
        let s = KeySet::of([60, 64, 67]);
        assert!(s.contains(64) && !s.contains(65));
        assert_eq!(s.len(), 3);
        assert!(s.covers(KeySet::of([60, 67])));
        assert!(!KeySet::of([60]).covers(s));
        assert_eq!(s.without(64).iter().collect::<Vec<_>>(), [60, 67]);
        assert!(KeySet::of([0, 127]).contains(127));
        assert!(KeySet::EMPTY.covers(KeySet::EMPTY));
    }

    /// Beginne innerhalb von 50 ms sind ein Akkord, genau 50 ms später ein neuer Haltepunkt;
    /// doppelte Tasten (zwei Stimmen) zählen einmal; Reihenfolge der Eingabe egal.
    #[test]
    fn chords_group_onsets_within_50_ms() {
        let p = WaitPlan::build([
            (1.0, 64),
            (0.0, 60),
            (0.03, 64),
            (0.049, 67),
            (0.05, 72),
            (1.0, 64),
            (1.2, 65),
        ]);
        assert_eq!(
            p.gates,
            [
                Gate {
                    time: 0.0,
                    keys: KeySet::of([60, 64, 67])
                },
                Gate {
                    time: 0.05,
                    keys: KeySet::of([72])
                },
                Gate {
                    time: 1.0,
                    keys: KeySet::of([64])
                },
                Gate {
                    time: 1.2,
                    keys: KeySet::of([65])
                },
            ]
        );
        assert_eq!(p.first_from(0.05), 1);
        assert_eq!(p.first_from(0.051), 2);
        assert!(WaitPlan::build([]).is_empty());
    }

    /// Eine gestaffelte Gruppe wird nicht endlos verlängert: Gemessen wird ab dem ersten Beginn.
    #[test]
    fn a_rolled_chord_is_measured_from_its_first_note() {
        let p = WaitPlan::build([(0.0, 60), (0.04, 64), (0.08, 67)]);
        assert_eq!(p.gates.len(), 2);
        assert_eq!(p.gates[1].time, 0.08);
    }

    #[test]
    fn a_chord_needs_every_key_in_any_order() {
        let mut w = waiter(&[(1.0, 60), (1.0, 64), (1.0, 67), (2.0, 62)]);
        assert_eq!(w.barrier(), Some(1.0));
        assert!(w.press(67, 1.0, W));
        assert!(w.press(60, 1.0, W));
        assert_eq!(w.barrier(), Some(1.0), "E fehlt noch");
        assert!(!w.press(67, 1.0, W), "doppelt zählt nicht neu");
        assert!(w.press(64, 1.0, W));
        assert!(w.next_is_free());
        assert_eq!(w.barrier(), Some(2.0));
        w.advance_to(1.01, W);
        assert_eq!(w.next_gate().map(|g| g.time), Some(2.0));
        assert_eq!(w.barrier(), Some(2.0));
    }

    #[test]
    fn wrong_keys_neither_count_nor_hurt() {
        let mut w = waiter(&[(1.0, 60), (1.0, 64)]);
        assert!(!w.press(61, 1.0, W));
        assert!(!w.press(65, 1.0, W));
        assert!(w.press(60, 1.0, W));
        assert!(!w.press(59, 1.0, W));
        assert!(w.press(64, 1.0, W));
        assert!(
            w.next_is_free(),
            "falsche Töne dazwischen machen nichts kaputt"
        );
    }

    #[test]
    fn a_press_counts_only_inside_the_window() {
        let mut w = waiter(&[(1.0, 60)]);
        assert!(!w.press(60, 0.7, W), "0,3 s zu früh");
        assert!(!w.next_is_free());
        assert!(w.press(60, 0.76, W), "0,24 s zu früh: zählt");
        assert!(w.next_is_free());
        // Bei halbem Tempo ist das Fenster in Song-Zeit halb so groß.
        let mut w = waiter(&[(1.0, 60)]);
        assert!(!w.press(60, 0.8, window(0.5)));
        assert!(w.press(60, 0.9, window(0.5)));
    }

    /// Schnelle Folge: Die Taste für den übernächsten Haltepunkt kommt vor der für den nächsten.
    #[test]
    fn early_presses_carry_over_to_the_following_gate() {
        let mut w = waiter(&[(1.0, 60), (1.1, 62), (3.0, 64)]);
        assert!(!w.press(62, 0.95, W), "gehört zum übernächsten");
        assert!(w.press(60, 0.97, W));
        w.advance_to(1.0001, W);
        assert!(w.next_is_free(), "62 mitgenommen");
        assert_eq!(w.barrier(), Some(3.0));
        // Ein Ton, der für den passierten Haltepunkt zählte, zählt nicht für den nächsten.
        let mut w = waiter(&[(1.0, 60), (1.1, 60)]);
        w.press(60, 1.0, W);
        w.advance_to(1.01, W);
        assert!(!w.next_is_free(), "Tonwiederholung neu anschlagen");
        // Übertrag nur, wenn der nächste Haltepunkt im Fenster liegt.
        let mut w = waiter(&[(1.0, 60), (2.0, 62)]);
        w.press(62, 0.9, W);
        w.press(60, 0.9, W);
        w.advance_to(1.01, W);
        assert!(!w.next_is_free(), "62 war 1,1 s zu früh");
    }

    #[test]
    fn seeking_forgets_presses() {
        let mut w = waiter(&[(1.0, 60), (2.0, 62)]);
        w.press(60, 1.0, W);
        w.seek(0.5);
        assert!(!w.next_is_free());
        w.seek(1.5);
        assert_eq!(w.next_gate().map(|g| g.time), Some(2.0));
        w.seek(1.0);
        assert_eq!(
            w.barrier(),
            Some(1.0),
            "Haltepunkt genau an der Position gilt"
        );
        w.seek(5.0);
        assert_eq!(w.barrier(), None);
    }

    #[test]
    fn without_a_plan_nothing_holds() {
        let mut w = Waiter::default();
        assert!(!w.is_active());
        assert_eq!(w.barrier(), None);
        assert!(!w.press(60, 0.0, W));
        w.advance_to(10.0, W);
        let old = w.set_plan(Some(plan(&[(1.0, 60)])), 0.0);
        assert!(old.is_none());
        assert_eq!(w.barrier(), Some(1.0));
        let old = w.set_plan(None, 0.0);
        assert!(old.is_some());
        assert_eq!(w.barrier(), None);
    }

    #[test]
    fn first_gate_in_a_loop() {
        let w = waiter(&[(1.0, 60), (2.0, 62), (4.0, 64)]);
        assert_eq!(w.first_gate_in(1.5, 3.0), Some(2.0));
        assert_eq!(w.first_gate_in(2.5, 3.0), None);
        assert_eq!(w.first_gate_in(1.0, 3.0), Some(1.0));
    }

    #[test]
    fn judging_presses() {
        let notes = [(1.0, 60), (1.0, 64), (2.0, 62)];
        assert!(judge(&notes, 1.0, 60, W));
        assert!(judge(&notes, 0.8, 64, W), "etwas zu früh");
        assert!(judge(&notes, 1.2, 64, W), "etwas zu spät");
        assert!(!judge(&notes, 1.3, 64, W), "zu spät");
        assert!(!judge(&notes, 1.0, 62, W), "falsche Taste");
        assert!(judge(&notes, 1.9, 62, W));
        assert!(!judge(&[], 1.0, 60, W));
    }
}
