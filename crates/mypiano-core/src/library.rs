//! Bibliothek: Einstellungen pro Song und die Liste der zuletzt geöffneten Songs.
//!
//! Rein: keine Datei, keine Uhr (`now` kommt als Argument), kein JSON und kein Hash. Lesen und
//! Schreiben der Datei (JSON, SHA-256 als Schlüssel) steht in `adapters::library_file`. Siehe
//! `docs/architecture.md` (*Bibliothek*) und [[0011-bibliothek-pro-song]].

use std::path::{Path, PathBuf};

use crate::aids::{CountInSettings, RampSettings};
use crate::hands::{Hand, HandEdits, HandMode};
use crate::lang::Lang;
use crate::playback::LoopSpan;
use crate::song::Voice;
use crate::song::mix::{VoiceMix, suggest_mix};
use crate::theory::NoteNaming;

/// Die Seitenleiste per Button auf- oder zugeklappt, bei schmalem oder breitem Fenster.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SidebarChoice {
    pub open: bool,
    /// Fenster beim Klick schmal (< `style::NARROW_W`).
    pub narrow: bool,
}

/// Version des Dateiformats. Neuere Dateien liest diese Version nicht (siehe [`LoadError`]).
pub const SCHEMA: u64 = 1;
/// So viele Songs zeigen Startbildschirm und Menü.
pub const RECENT_LEN: usize = 10;
/// Höchstens so viele Songs merkt sich die Bibliothek (die am längsten nicht geöffneten fallen
/// zuerst weg).
pub const MAX_ENTRIES: usize = 500;
/// Gespeichert wird so lange nach der letzten Änderung (Sekunden).
pub const SAVE_DELAY_S: f64 = 1.0;

/// Schlüssel eines Songs: SHA-256 des Dateiinhalts (hex, klein). Bleibt beim Umbenennen und
/// Verschieben gleich.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SongKey(pub String);

impl SongKey {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Stimme über Songs hinweg: Spur und Kanal, so wie der Import Stimmen bildet (nicht der Index
/// und nicht der Name, beide verschieben sich leichter), dazu die Hand einer geteilten
/// Klavierstimme. Einträge von vor Schritt 13 haben keine Hand (siehe [`restore_mix`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VoiceId {
    pub track: usize,
    pub channel: u8,
    pub hand: Option<Hand>,
}

impl VoiceId {
    pub fn of(voice: &Voice) -> VoiceId {
        VoiceId {
            track: voice.track,
            channel: voice.channel,
            hand: voice.hand,
        }
    }

    /// Dieselbe Spur und derselbe Kanal, ohne Hand (so hieß die Stimme vor der Trennung).
    pub fn whole(self) -> VoiceId {
        VoiceId { hand: None, ..self }
    }
}

/// Was pro Song wiederhergestellt wird.
#[derive(Debug, Clone, PartialEq)]
pub struct SongSettings {
    pub voices: Vec<(VoiceId, VoiceMix)>,
    pub speed_pct: f32,
    pub loop_span: Option<LoopSpan>,
    pub loop_on: bool,
    pub position_s: f64,
    /// Eigene SoundFont für diesen Song (Dateiname im SoundFont-Ordner), sonst die globale.
    pub soundfont: Option<String>,
    /// Eigene Klangquelle MIDI-Ausgang (Portname) für diesen Song. Gilt vor `soundfont`, die
    /// dann der Rückfall ist, wenn das Gerät fehlt.
    pub midi_out: Option<String>,
    /// Übemodus (welche Hand geübt wird).
    pub hand_mode: HandMode,
    /// Manueller Trennpunkt der Hände (MIDI-Nummer, ab der die rechte Hand spielt), sonst
    /// automatisch.
    pub hand_split: Option<u8>,
    /// Trennpunkt pro Abschnitt und Hand einzelner Noten (Schritt 18; ältere Einträge: keine).
    pub hand_edits: HandEdits,
    /// Vorzähler (Schritt 15; ältere Einträge: aus).
    pub count_in: CountInSettings,
    /// Tempo steigern (Schritt 15; ältere Einträge: Standard, aus).
    pub tempo_ramp: RampSettings,
    /// Enthalten `voices` Lautstärken? Einträge vor Schritt 16 nicht: dann gelten die
    /// Standard-Lautstärken ([`HandMode::standard_volumes`]).
    pub volumes_saved: bool,
}

impl Default for SongSettings {
    fn default() -> SongSettings {
        SongSettings {
            voices: Vec::new(),
            speed_pct: 100.0,
            loop_span: None,
            loop_on: false,
            position_s: 0.0,
            soundfont: None,
            midi_out: None,
            hand_mode: HandMode::Both,
            hand_split: None,
            hand_edits: HandEdits::default(),
            count_in: CountInSettings::default(),
            tempo_ramp: RampSettings::default(),
            volumes_saved: true,
        }
    }
}

/// Ein Song der Bibliothek.
#[derive(Debug, Clone, PartialEq)]
pub struct SongEntry {
    pub key: SongKey,
    /// Pfad, unter dem der Song zuletzt geöffnet wurde.
    pub path: PathBuf,
    pub title: String,
    pub duration_s: f64,
    /// Unix-Sekunden.
    pub last_opened: u64,
    /// In der Liste „Zuletzt geöffnet“ (Entfernen und „Liste leeren“ setzen es zurück, die
    /// Einstellungen bleiben).
    pub recent: bool,
    /// `None`: noch nichts gespeichert (gerade erst geöffnet).
    pub settings: Option<SongSettings>,
}

/// Einstellungen für alle Songs.
#[derive(Debug, Clone, PartialEq)]
pub struct Globals {
    pub note_names: bool,
    /// Sprache der Oberfläche (Menü „Aa“). `None`: wie das System
    /// ([`crate::lang::Lang::from_system`], [[0026-zwei-sprachen-texttabelle]]).
    pub ui_lang: Option<Lang>,
    /// Notennamen-System (Menü „Aa“). `None`: nicht gewählt, es folgt der Sprache
    /// ([`Lang::note_naming`]).
    pub note_naming: Option<NoteNaming>,
    /// Akkord-Markierungen in der Roll (Menü „Aa“, Schritt 16; Standard an).
    pub chord_marks: bool,
    /// Dynamik als Helligkeit der Balken (Menü „Aa“; Standard an, flache Dateien zeigen nichts).
    pub dynamics: bool,
    /// Pedal-Spur in der Roll (Menü „Aa“; Standard an).
    pub pedal: bool,
    /// Wahl der Seitenleiste per Button (`None`: Automatik).
    pub sidebar: Option<SidebarChoice>,
    /// „Meine Töne über die App spielen“ (MIDI-Keyboard). Standard aus: Viele E-Pianos klingen
    /// selbst, dann wäre jeder Ton doppelt.
    pub play_own_notes: bool,
    /// Gewählte SoundFont (Dateiname im SoundFont-Ordner). `None`: die alphabetisch erste.
    /// Mit `midi_out` der Rückfall, wenn das Gerät fehlt.
    pub soundfont: Option<String>,
    /// Klangquelle MIDI-Ausgang (Portname), gilt vor `soundfont`.
    pub midi_out: Option<String>,
    /// Latenz-Ausgleich pro MIDI-Ausgang (Portname, Millisekunden).
    pub midi_latency_ms: Vec<(String, f64)>,
    /// MIDI-Keyboard (Name des Eingangs), gewählt oder weil es Noten geschickt hat.
    pub keyboard: Option<String>,
}

impl Default for Globals {
    fn default() -> Globals {
        Globals {
            note_names: true,
            ui_lang: None,
            note_naming: None,
            chord_marks: true,
            dynamics: true,
            pedal: true,
            sidebar: None,
            play_own_notes: false,
            soundfont: None,
            midi_out: None,
            midi_latency_ms: Vec::new(),
            keyboard: None,
        }
    }
}

/// Größter Latenz-Ausgleich (ms).
pub const MAX_LATENCY_MS: f64 = 500.0;

/// Wie ein geöffneter Song zu einem Eintrag fand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Match {
    /// Derselbe Inhalt (auch unter neuem Pfad).
    Same,
    /// Anderer Inhalt unter dem Pfad eines bekannten Eintrags: übernommen und umgeschlüsselt.
    Changed,
    /// Unbekannt: neuer Eintrag.
    New,
}

/// Größte Nachjustierung von Hand, in dB.
pub const TRIM_MAX_DB: f64 = 12.0;
/// Größter Ausgleich insgesamt (Messung + Nachjustierung), in dB.
pub const GAIN_MAX_DB: f64 = 18.0;

/// Datei einer SoundFont ohne Inhalt: Name, Größe, Änderungszeit. Passt sie zu einem
/// Eintrag, gilt dessen Hash, ohne die Datei zu hashen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontStamp {
    pub file: String,
    pub size: u64,
    /// Sekunden seit 1970.
    pub modified: u64,
}

/// Gemessene Lautheit einer SoundFont und die Nachjustierung von Hand
/// ([[0028-limiter-und-lautstaerke-ausgleich]]). Schlüssel ist der SHA-256 der Datei.
#[derive(Debug, Clone, PartialEq)]
pub struct FontLevel {
    pub sha256: String,
    pub stamp: FontStamp,
    /// Lautheit des Referenzstücks mit dieser SoundFont (LUFS).
    pub lufs: f64,
    pub trim_db: f64,
    /// Version von Messung und Referenzstück; eine andere gilt als nicht gemessen.
    pub method: u32,
}

impl FontLevel {
    /// Ausgleich bis zur Lautheit `reference_lufs` plus Nachjustierung, in dB, begrenzt.
    pub fn gain_db(&self, reference_lufs: f64) -> f64 {
        let gain = reference_lufs - self.lufs + self.trim_db.clamp(-TRIM_MAX_DB, TRIM_MAX_DB);
        if gain.is_finite() {
            gain.clamp(-GAIN_MAX_DB, GAIN_MAX_DB)
        } else {
            0.0
        }
    }

    /// Wie [`FontLevel::gain_db`], als Faktor.
    pub fn gain(&self, reference_lufs: f64) -> f32 {
        10f64.powf(self.gain_db(reference_lufs) / 20.0) as f32
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Library {
    pub globals: Globals,
    pub songs: Vec<SongEntry>,
    /// Gemessene SoundFonts.
    pub fonts: Vec<FontLevel>,
}

/// Suche in gemessenen SoundFonts (auch auf einer Kopie im Hintergrund).
pub fn font_by_stamp<'a>(fonts: &'a [FontLevel], stamp: &FontStamp) -> Option<&'a FontLevel> {
    fonts.iter().find(|f| &f.stamp == stamp)
}

pub fn font_by_hash<'a>(fonts: &'a [FontLevel], sha256: &str) -> Option<&'a FontLevel> {
    fonts.iter().find(|f| f.sha256 == sha256)
}

impl Library {
    pub fn find(&self, key: &SongKey) -> Option<&SongEntry> {
        self.songs.iter().find(|e| &e.key == key)
    }

    /// Eintrag einer SoundFont übernehmen (per Hash ersetzt, sonst neu). `true`, wenn sich
    /// etwas geändert hat.
    pub fn record_font(&mut self, level: FontLevel) -> bool {
        match self.fonts.iter_mut().find(|f| f.sha256 == level.sha256) {
            Some(known) if *known == level => false,
            Some(known) => {
                *known = level;
                true
            }
            None => {
                self.fonts.push(level);
                true
            }
        }
    }

    /// Nachjustierung einer SoundFont setzen (begrenzt). Der neue Eintrag, falls es ihn gibt.
    pub fn set_font_trim(&mut self, sha256: &str, trim_db: f64) -> Option<&FontLevel> {
        let level = self.fonts.iter_mut().find(|f| f.sha256 == sha256)?;
        if trim_db.is_finite() {
            level.trim_db = trim_db.clamp(-TRIM_MAX_DB, TRIM_MAX_DB);
        }
        Some(level)
    }

    /// Song geöffnet: Eintrag per Hash finden, sonst per Pfad (Datei geändert, dann
    /// umgeschlüsselt), sonst neu anlegen. Pfad, Titel, Dauer und Zeitpunkt werden
    /// aktualisiert, der Song kommt (wieder) in die Liste. Gibt die gespeicherten Einstellungen
    /// zurück, falls es welche gibt.
    pub fn open(
        &mut self,
        key: &SongKey,
        path: &Path,
        title: &str,
        duration_s: f64,
        now: u64,
    ) -> (Match, Option<SongSettings>) {
        let (found, i) = match self.songs.iter().position(|e| &e.key == key) {
            Some(i) => (Match::Same, i),
            None => match self.songs.iter().position(|e| e.path == path) {
                Some(i) => (Match::Changed, i),
                None => {
                    self.songs.push(SongEntry {
                        key: key.clone(),
                        path: path.to_path_buf(),
                        title: title.to_string(),
                        duration_s,
                        last_opened: now,
                        recent: true,
                        settings: None,
                    });
                    (Match::New, self.songs.len() - 1)
                }
            },
        };
        let entry = &mut self.songs[i];
        entry.key = key.clone();
        entry.path = path.to_path_buf();
        entry.title = title.to_string();
        entry.duration_s = duration_s;
        entry.last_opened = now;
        entry.recent = true;
        let settings = entry.settings.clone();
        self.prune();
        (found, settings)
    }

    /// Einstellungen eines Songs übernehmen (nichts, wenn er nicht in der Bibliothek ist).
    pub fn update(&mut self, key: &SongKey, settings: SongSettings) {
        if let Some(e) = self.songs.iter_mut().find(|e| &e.key == key) {
            e.settings = Some(settings);
        }
    }

    /// Die zuletzt geöffneten Songs, neueste zuerst.
    pub fn recent(&self, n: usize) -> Vec<&SongEntry> {
        let mut list: Vec<&SongEntry> = self.songs.iter().filter(|e| e.recent).collect();
        list.sort_by_key(|e| std::cmp::Reverse(e.last_opened));
        list.truncate(n);
        list
    }

    /// Aus der Liste nehmen (Einstellungen bleiben).
    pub fn forget_recent(&mut self, key: &SongKey) {
        if let Some(e) = self.songs.iter_mut().find(|e| &e.key == key) {
            e.recent = false;
        }
    }

    /// „Liste leeren“: alle aus der Liste, Einstellungen bleiben.
    pub fn clear_recent(&mut self) {
        for e in &mut self.songs {
            e.recent = false;
        }
    }

    /// Höchstens [`MAX_ENTRIES`]: die am längsten nicht geöffneten fallen weg.
    fn prune(&mut self) {
        if self.songs.len() <= MAX_ENTRIES {
            return;
        }
        self.songs.sort_by_key(|e| std::cmp::Reverse(e.last_opened));
        self.songs.truncate(MAX_ENTRIES);
    }
}

/// Auswahl für die Stimmen eines Songs: zuerst der Vorschlag, darüber die gespeicherten
/// Stimmen per ID. Unbekannte Stimmen behalten den Vorschlag, gespeicherte ohne passende Stimme
/// fallen weg. **Migration:** Eine Hand ohne eigenen Eintrag bekommt den Eintrag ihrer
/// Klavierstimme von vor der Trennung (gleiche Spur und gleicher Kanal, ohne Hand).
pub fn restore_mix(voices: &[Voice], saved: &[(VoiceId, VoiceMix)]) -> Vec<VoiceMix> {
    let mut mix = suggest_mix(voices);
    for (m, voice) in mix.iter_mut().zip(voices) {
        let id = VoiceId::of(voice);
        let found = saved.iter().find(|(i, _)| *i == id).or_else(|| {
            id.hand
                .and_then(|_| saved.iter().find(|(i, _)| *i == id.whole()))
        });
        if let Some((_, s)) = found {
            *m = *s;
        }
    }
    mix
}

/// Stimmen-Auswahl zum Speichern (Reihenfolge = `voices`).
pub fn voice_settings(voices: &[Voice], mix: &[VoiceMix]) -> Vec<(VoiceId, VoiceMix)> {
    voices
        .iter()
        .zip(mix)
        .map(|(v, m)| (VoiceId::of(v), *m))
        .collect()
}

/// Gespeicherter Loop, falls er zum Song passt: gültig und A vor dem Ende (`grid_end` = letzte
/// Taktgrenze, B darf bis dahin reichen).
pub fn fitting_loop(span: Option<LoopSpan>, grid_end: f64) -> Option<LoopSpan> {
    let span = span?;
    let span = LoopSpan::new(span.start, span.end.min(grid_end))?;
    (span.start < grid_end).then_some(span)
}

/// Gespeicherte Position, falls sie im Song liegt, sonst der Anfang.
pub fn fitting_position(position_s: f64, duration_s: f64) -> f64 {
    if position_s.is_finite() && position_s > 0.0 && position_s < duration_s {
        position_s
    } else {
        0.0
    }
}

// ─────────── Gebündeltes Speichern ───────────

/// Speichern erst, wenn eine Weile nichts mehr geändert wurde. Zeiten in Sekunden auf einer
/// beliebigen, monotonen Uhr (bei uns Runes `poll`-Zeit).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Debounce {
    delay: f64,
    due: Option<f64>,
}

impl Debounce {
    pub fn new(delay: f64) -> Debounce {
        Debounce { delay, due: None }
    }

    /// Etwas hat sich geändert: Frist neu ab `now`.
    pub fn poke(&mut self, now: f64) {
        self.due = Some(now + self.delay);
    }

    /// Wann gespeichert werden soll, falls etwas ansteht.
    pub fn due(&self) -> Option<f64> {
        self.due
    }

    /// `true` (einmal), wenn die Frist um ist.
    pub fn fire(&mut self, now: f64) -> bool {
        match self.due {
            Some(due) if now >= due => {
                self.due = None;
                true
            }
            _ => false,
        }
    }

    /// Ansteht nichts mehr (gerade gespeichert).
    pub fn cancel(&mut self) {
        self.due = None;
    }
}

// ─────────── Anzeige ───────────

/// Wie lange etwas her ist, gerundet für „zuletzt geübt vor …“ (den Text baut die App).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ago {
    JustNow,
    Minutes(u64),
    Hours(u64),
    Yesterday,
    Days(u64),
    Weeks(u64),
    Months(u64),
    Years(u64),
}

/// Wie lange `then` vor `now` liegt (Unix-Sekunden).
pub fn ago(now: u64, then: u64) -> Ago {
    let s = now.saturating_sub(then);
    const MIN: u64 = 60;
    const HOUR: u64 = 60 * MIN;
    const DAY: u64 = 24 * HOUR;
    match s {
        _ if s < MIN => Ago::JustNow,
        _ if s < HOUR => Ago::Minutes(s / MIN),
        _ if s < DAY => Ago::Hours(s / HOUR),
        _ if s < 2 * DAY => Ago::Yesterday,
        _ if s < 7 * DAY => Ago::Days(s / DAY),
        _ if s < 30 * DAY => Ago::Weeks(s / (7 * DAY)),
        _ if s < 365 * DAY => Ago::Months(s / (30 * DAY)),
        _ => Ago::Years(s / (365 * DAY)),
    }
}

#[cfg(any(test, feature = "test-support"))]
pub mod tests {
    use super::*;

    // Nur die Tests selbst lesen Songs (mit `test-support` allein ungenutzt).
    #[cfg(test)]
    use crate::song::Song;

    pub const SONG: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/midi/test.mid");

    pub const FORMAT0: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/midi/test-format0.mid"
    );

    pub fn key(s: &str) -> SongKey {
        SongKey(s.to_string())
    }

    pub fn settings() -> SongSettings {
        SongSettings {
            voices: vec![
                (
                    VoiceId {
                        track: 1,
                        channel: 0,
                        hand: None,
                    },
                    VoiceMix::OFF,
                ),
                (
                    VoiceId {
                        track: 2,
                        channel: 9,
                        hand: None,
                    },
                    VoiceMix::SHOWN.with_volume(35),
                ),
            ],
            speed_pct: 65.0,
            loop_span: LoopSpan::new(4.0, 8.0),
            loop_on: true,
            position_s: 5.25,
            soundfont: Some("Klavier.sf2".into()),
            midi_out: Some("MB PRO.DX".into()),
            hand_mode: HandMode::Right,
            hand_split: Some(62),
            hand_edits: HandEdits {
                sections: vec![
                    crate::hands::SectionSplit {
                        start: 4.0,
                        end: 8.0,
                        split: Some(55),
                    },
                    crate::hands::SectionSplit {
                        start: 12.5,
                        end: 16.25,
                        split: None,
                    },
                ],
                notes: vec![crate::hands::NoteHand {
                    midi: 64,
                    start_s: 5.125,
                    hand: Hand::Left,
                }],
            },
            count_in: CountInSettings {
                bars: 2,
                each_pass: true,
            },
            tempo_ramp: RampSettings {
                on: true,
                start_pct: 50,
                target_pct: 90,
                step_pct: 3,
                clean_only: true,
            },
            volumes_saved: true,
        }
    }

    /// Umbenannt oder verschoben: derselbe Hash findet denselben Eintrag, Pfad und Titel
    /// ziehen nach, die Einstellungen bleiben.
    #[test]
    fn a_renamed_file_is_recognized_by_its_hash() {
        let mut lib = Library::default();
        let k = key("aa");
        assert_eq!(
            lib.open(&k, Path::new("/a/Etüde.mid"), "Etüde", 60.0, 100),
            (Match::New, None)
        );
        lib.update(&k, settings());
        let (found, restored) = lib.open(&k, Path::new("/b/Etüde neu.mid"), "Etüde neu", 60.0, 200);
        assert_eq!(found, Match::Same);
        assert_eq!(restored, Some(settings()));
        assert_eq!(lib.songs.len(), 1);
        let e = &lib.songs[0];
        assert_eq!(e.path, Path::new("/b/Etüde neu.mid"));
        assert_eq!(e.title, "Etüde neu");
        assert_eq!(e.last_opened, 200);
    }

    /// Anderer Inhalt unter bekanntem Pfad (Datei bearbeitet): Eintrag übernommen und
    /// umgeschlüsselt.
    #[test]
    fn a_changed_file_under_a_known_path_keeps_its_settings() {
        let mut lib = Library::default();
        lib.open(&key("old"), Path::new("/a/x.mid"), "x", 60.0, 100);
        lib.update(&key("old"), settings());
        let (found, restored) = lib.open(&key("new"), Path::new("/a/x.mid"), "x", 62.0, 200);
        assert_eq!(found, Match::Changed);
        assert_eq!(restored, Some(settings()));
        assert!(lib.find(&key("old")).is_none());
        assert_eq!(lib.find(&key("new")).unwrap().duration_s, 62.0);
        // Ein anderer Song unter anderem Pfad bleibt neu.
        assert_eq!(
            lib.open(&key("other"), Path::new("/a/y.mid"), "y", 1.0, 300)
                .0,
            Match::New
        );
    }

    #[test]
    fn recent_lists_newest_first_and_forgetting_keeps_settings() {
        let mut lib = Library::default();
        for i in 0..12u64 {
            let k = key(&format!("k{i}"));
            lib.open(
                &k,
                &PathBuf::from(format!("/s/{i}.mid")),
                &format!("S{i}"),
                1.0,
                100 + i,
            );
        }
        let recent: Vec<&str> = lib
            .recent(RECENT_LEN)
            .iter()
            .map(|e| e.title.as_str())
            .collect();
        assert_eq!(recent.len(), 10);
        assert_eq!(recent[0], "S11");
        assert_eq!(recent[9], "S2");

        lib.update(&key("k11"), settings());
        lib.forget_recent(&key("k11"));
        assert_eq!(lib.recent(RECENT_LEN)[0].title, "S10");
        assert_eq!(lib.find(&key("k11")).unwrap().settings, Some(settings()));

        lib.clear_recent();
        assert!(lib.recent(RECENT_LEN).is_empty());
        // Wieder geöffnet: wieder in der Liste, Einstellungen da.
        let (_, restored) = lib.open(&key("k11"), Path::new("/s/11.mid"), "S11", 1.0, 500);
        assert_eq!(restored, Some(settings()));
        assert_eq!(lib.recent(RECENT_LEN).len(), 1);
    }

    #[test]
    fn the_library_keeps_at_most_max_entries() {
        let mut lib = Library::default();
        for i in 0..(MAX_ENTRIES as u64 + 5) {
            let k = key(&format!("k{i}"));
            lib.open(&k, &PathBuf::from(format!("/s/{i}.mid")), "s", 1.0, i);
        }
        assert_eq!(lib.songs.len(), MAX_ENTRIES);
        assert!(lib.find(&key("k0")).is_none(), "der älteste fällt weg");
        assert!(lib.find(&key(&format!("k{}", MAX_ENTRIES + 4))).is_some());
    }

    /// Bekannte Stimmen nach ID, unbekannte mit Vorschlag, Überzählige fallen weg.
    #[test]
    fn restore_mix_matches_voices_by_track_and_channel() {
        let song = Song::load(FORMAT0).unwrap();
        let suggested = suggest_mix(&song.voices);
        assert!(song.voices.len() >= 3);
        // Gespeichert nur für die zweite Stimme (umgekehrt) und eine, die es nicht gibt.
        let second = VoiceId::of(&song.voices[1]);
        let flipped = VoiceMix {
            visible: !suggested[1].visible,
            audible: !suggested[1].audible,
            ..suggested[1]
        };
        let saved = vec![
            (
                VoiceId {
                    track: 99,
                    channel: 3,
                    hand: None,
                },
                VoiceMix::SHOWN,
            ),
            (second, flipped),
        ];
        let mix = restore_mix(&song.voices, &saved);
        assert_eq!(mix.len(), song.voices.len());
        assert_eq!(mix[1], flipped);
        for i in (0..mix.len()).filter(|&i| i != 1) {
            assert_eq!(mix[i], suggested[i], "Stimme {i} behält den Vorschlag");
        }
        // Hin und zurück über die IDs ergibt dieselbe Auswahl.
        assert_eq!(
            restore_mix(&song.voices, &voice_settings(&song.voices, &mix)),
            mix
        );
    }

    #[test]
    fn loop_and_position_must_fit_the_song() {
        let span = LoopSpan::new(4.0, 8.0);
        assert_eq!(fitting_loop(span, 10.0), span);
        assert_eq!(fitting_loop(span, 6.0), LoopSpan::new(4.0, 6.0));
        assert_eq!(fitting_loop(span, 4.0), None);
        assert_eq!(fitting_loop(None, 10.0), None);
        assert_eq!(fitting_position(5.0, 10.0), 5.0);
        assert_eq!(fitting_position(10.0, 10.0), 0.0);
        assert_eq!(fitting_position(f64::NAN, 10.0), 0.0);
    }

    #[test]
    fn debounce_fires_once_after_the_last_change() {
        let mut d = Debounce::new(SAVE_DELAY_S);
        assert!(!d.fire(5.0));
        d.poke(0.0);
        d.poke(0.6); // weitere Änderung verschiebt die Frist
        assert_eq!(d.due(), Some(1.6));
        assert!(!d.fire(1.0));
        assert!(!d.fire(1.59));
        assert!(d.fire(1.6));
        assert!(!d.fire(1.7), "nur einmal");
        assert_eq!(d.due(), None);
        d.poke(2.0);
        d.cancel();
        assert!(!d.fire(10.0));
    }

    #[test]
    fn ago_rounds_to_the_largest_unit() {
        let now = 100_000_000;
        assert_eq!(ago(now, now - 5), Ago::JustNow);
        assert_eq!(ago(now, now - 60), Ago::Minutes(1));
        assert_eq!(ago(now, now - 59 * 60), Ago::Minutes(59));
        assert_eq!(ago(now, now - 3600), Ago::Hours(1));
        assert_eq!(ago(now, now - 5 * 3600), Ago::Hours(5));
        assert_eq!(ago(now, now - 30 * 3600), Ago::Yesterday);
        assert_eq!(ago(now, now - 3 * 86_400), Ago::Days(3));
        assert_eq!(ago(now, now - 7 * 86_400), Ago::Weeks(1));
        assert_eq!(ago(now, now - 20 * 86_400), Ago::Weeks(2));
        assert_eq!(ago(now, now - 40 * 86_400), Ago::Months(1));
        assert_eq!(ago(now, now - 400 * 86_400), Ago::Years(1));
        assert_eq!(ago(now, now + 100), Ago::JustNow, "Uhr zurückgestellt");
    }

    #[cfg(test)]
    fn level(sha: &str, file: &str, lufs: f64) -> FontLevel {
        FontLevel {
            sha256: sha.into(),
            stamp: FontStamp {
                file: file.into(),
                size: 10,
                modified: 1,
            },
            lufs,
            trim_db: 0.0,
            method: 1,
        }
    }

    #[test]
    fn font_levels_are_found_by_stamp_or_hash_and_replaced_by_hash() {
        let mut lib = Library::default();
        assert!(lib.record_font(level("aa", "A.sf2", -12.0)));
        assert!(!lib.record_font(level("aa", "A.sf2", -12.0)), "unverändert");
        assert!(lib.record_font(level("bb", "B.sf2", -20.0)));
        let stamp = lib.fonts[0].stamp.clone();
        assert_eq!(font_by_stamp(&lib.fonts, &stamp).unwrap().sha256, "aa");
        // Umbenannt: neuer Name, gleicher Hash → derselbe Eintrag.
        let renamed = level("aa", "A neu.sf2", -12.0);
        assert!(lib.record_font(renamed));
        assert_eq!(lib.fonts.len(), 2);
        assert!(font_by_stamp(&lib.fonts, &stamp).is_none());
        assert_eq!(
            font_by_hash(&lib.fonts, "aa").unwrap().stamp.file,
            "A neu.sf2"
        );
        assert_eq!(lib.set_font_trim("bb", 40.0).unwrap().trim_db, TRIM_MAX_DB);
        assert!(lib.set_font_trim("zz", 1.0).is_none());
    }

    #[test]
    fn gain_follows_the_reference_and_the_trim_within_limits() {
        let mut l = level("aa", "A.sf2", -12.0);
        assert!((l.gain_db(-24.0) + 12.0).abs() < 1e-12);
        l.trim_db = 2.0;
        assert!((l.gain_db(-24.0) + 10.0).abs() < 1e-12);
        assert!((l.gain(-24.0) - 10f32.powf(-0.5)).abs() < 1e-6);
        l.lufs = -60.0;
        assert_eq!(l.gain_db(-24.0), GAIN_MAX_DB);
        l.lufs = f64::NAN;
        assert_eq!(l.gain_db(-24.0), 0.0);
    }
}
