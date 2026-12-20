//! Welcher Ausschnitt der Roll gemountet ist (Schritt 17 Teil 2, [[0003-zeitachse-live-bindings]]).
//!
//! Rune läuft in jedem Frame über alle Knoten des Baums, auch über die unsichtbaren (gemessen
//! ~0,8 µs pro Knoten und Frame, siehe `docs/performance.md`). Die Roll mountet deshalb nicht
//! alle Noten des Songs, sondern nur die des aktuellen und des nächsten Abschnitts. Ein
//! Abschnitt ist so lang, wie die Roll gleichzeitig zeigt. Verlässt die Position ihren
//! Abschnitt (Wiedergabe, Ziehen, Seek, Loop-Sprung), baut `view` neu; dazwischen nie.
//!
//! `view` merkt sich den gebauten Ausschnitt ([`State::roll_window`]), `poll` vergleicht ihn zu
//! Beginn jedes Frames mit dem, der zur Position gehört ([`State::roll_window_moved`]).

use super::*;

/// Rand unter dem Abschnitt (Anteil eines Abschnitts): Die Display-Clock kann der Uhr, mit der
/// `poll` prüft, ein paar Millisekunden hinterherlaufen.
const MARGIN_BELOW: f64 = 0.25;
/// Rand über dem nächsten Abschnitt: deckt die Zeit bis zum Neubau nach einem Wechsel.
const MARGIN_ABOVE: f64 = 0.5;
/// Rand unter dem Loop-Anfang: eine ganze Abschnittslänge, damit der Vorzähler davor (siehe
/// [`RollWindow::at`]) im selben Ausschnitt bleibt.
const MARGIN_BELOW_LOOP: f64 = 1.0;
/// Kürzester Abschnitt (s), falls die Roll sehr niedrig ist.
const MIN_SPAN_S: f64 = 1.0;

/// Ein gemounteter Ausschnitt der Roll: Abschnitt `section` (Länge `span_s`), bei aktivem
/// Loop zusätzlich der Bereich ab dem Loop-Anfang (`loop_start`), damit der Sprung zurück nie
/// ein Bild ohne Noten zeigt. `Default` (`span_s = 0`): keine Roll gebaut.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RollWindow {
    pub span_s: f64,
    pub section: i64,
    pub loop_start: Option<f64>,
}

impl RollWindow {
    /// Der Ausschnitt für die Position `pos`, wenn die Roll `visible_s` Sekunden zeigt. Bis
    /// eine Abschnittslänge vor dem Loop-Anfang bzw. vor 0 (Vorzähler) zählt die Position zum
    /// Anfang: Sonst baute jeder Durchlauf mit Vorzähler zweimal neu.
    pub fn at(pos: f64, visible_s: f64, loop_start: Option<f64>) -> RollWindow {
        let span_s = visible_s.max(MIN_SPAN_S);
        let lead_in = |start: f64| (start - span_s..start).contains(&pos);
        let pos = match loop_start {
            Some(a) if lead_in(a) => a,
            _ if lead_in(0.0) => 0.0,
            _ => pos,
        };
        RollWindow {
            span_s,
            section: (pos / span_s).floor() as i64,
            loop_start,
        }
    }

    pub fn is_set(&self) -> bool {
        self.span_s > 0.0
    }

    /// Zeitbereich (Song-Sekunden) ab `from`: zwei Abschnitte mit Rändern.
    fn range_from(&self, from: f64, below: f64) -> (f64, f64) {
        let s = self.span_s;
        (from - below * s, from + (2.0 + MARGIN_ABOVE) * s)
    }

    /// Wird eine Note (oder Markierung) von `start` bis `end` gemountet?
    pub fn mounts(&self, start: f64, end: f64) -> bool {
        let overlaps = |(lo, hi): (f64, f64)| end >= lo && start <= hi;
        overlaps(self.range_from(self.section as f64 * self.span_s, MARGIN_BELOW))
            || self
                .loop_start
                .is_some_and(|a| overlaps(self.range_from(a, MARGIN_BELOW_LOOP)))
    }
}

impl State {
    /// Loop-Anfang, wenn der Loop an ist (dorthin springt die Wiedergabe zurück).
    pub fn active_loop_start(&self) -> Option<f64> {
        self.loop_range.filter(|_| self.loop_on).map(|l| l.start)
    }

    /// Der Ausschnitt, der zur gerade gezeigten Position gehört (Vorschau beim Ziehen, sonst
    /// die Uhr), bei `visible_s` sichtbaren Sekunden.
    pub fn roll_window_now(&self, visible_s: f64) -> RollWindow {
        let pos = self.scrub.position(self.clock.as_ref());
        RollWindow::at(pos, visible_s, self.active_loop_start())
    }

    /// Hat die Position den gemounteten Ausschnitt verlassen? Dann muss `view` neu laufen
    /// (aus `poll`, einmal pro Frame).
    pub(crate) fn roll_window_moved(&self) -> bool {
        let built = self.roll_window.get();
        built.is_set() && self.roll_window_now(built.span_s) != built
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_are_as_long_as_the_visible_roll() {
        let w = RollWindow::at(9.0, 4.0, None);
        assert_eq!((w.span_s, w.section), (4.0, 2));
        assert_eq!(
            RollWindow::at(-5.0, 4.0, None).section,
            -2,
            "weit vor dem Song"
        );
        assert_eq!(RollWindow::at(3.0, 0.2, None).span_s, MIN_SPAN_S);
    }

    /// Sichtbar ist bei Position `p` der Bereich `p … p + span`. Er liegt für jede Position im
    /// Abschnitt (und eine halbe Abschnittslänge danach) im gemounteten Bereich.
    #[test]
    fn everything_visible_is_mounted_until_the_next_rebuild() {
        let span = 4.0;
        let w = RollWindow::at(8.0, span, None);
        for i in 0..=60 {
            let p = 8.0 + f64::from(i) * 0.1; // 8 … 14 s: Abschnitt 2 und eine halbe Länge
            assert!(w.mounts(p, p) && w.mounts(p + span, p + span), "bei {p}");
        }
        // Eine lange Note, die vorher begann und noch klingt, gehört dazu.
        assert!(w.mounts(1.0, 8.5));
        // Weit weg: nicht gemountet.
        assert!(!w.mounts(0.0, 6.5));
        assert!(!w.mounts(19.0, 20.0));
    }

    /// Vorzähler vor dem Loop-Anfang oder vor dem Song: derselbe Ausschnitt wie am Anfang, und
    /// was er zeigt (ab der Position eine Abschnittslänge), ist gemountet.
    #[test]
    fn a_count_in_stays_in_the_section_of_its_start() {
        let span = 4.0;
        let at_a = RollWindow::at(10.0, span, Some(10.0));
        for lead in [0.1, 2.0, 3.9] {
            let w = RollWindow::at(10.0 - lead, span, Some(10.0));
            assert_eq!(w, at_a, "{lead} s vor A");
            assert!(w.mounts(10.0 - lead, 10.0 - lead + span));
        }
        assert_ne!(
            RollWindow::at(5.0, span, Some(10.0)),
            at_a,
            "weiter davor: eigener Abschnitt"
        );
        assert_eq!(
            RollWindow::at(-2.0, span, None),
            RollWindow::at(0.0, span, None)
        );
    }

    #[test]
    fn an_active_loop_also_mounts_its_start() {
        let w = RollWindow::at(40.0, 4.0, Some(10.0));
        assert!(w.mounts(10.0, 10.5) && w.mounts(17.0, 17.5));
        assert!(w.mounts(41.0, 41.5));
        assert!(!w.mounts(25.0, 26.0));
    }
}
