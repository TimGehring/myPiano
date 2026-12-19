//! Bibliothek: Einstellungen pro Song und die Liste der zuletzt geöffneten Songs.
//!
//! Rein: keine Datei, keine Uhr (`now` kommt als Argument). Lesen und Schreiben der Datei steht
//! in [`store`]. Siehe `docs/architecture.md` (*Bibliothek*) und [[0011-bibliothek-pro-song]].

pub mod store;

use std::path::{Path, PathBuf};

use rune_json::Value;

use crate::playback::LoopSpan;
use crate::song::Voice;
use crate::song::mix::{VoiceMix, suggest_mix};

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
    pub fn of(bytes: &[u8]) -> SongKey {
        SongKey(rune_sha::hex_lower(&rune_sha::sha256(bytes)))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Stimme über Songs hinweg: Spur und Kanal, so wie der Import Stimmen bildet (nicht der Index
/// und nicht der Name, beide verschieben sich leichter).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VoiceId {
    pub track: usize,
    pub channel: u8,
}

impl VoiceId {
    pub fn of(voice: &Voice) -> VoiceId {
        VoiceId {
            track: voice.track,
            channel: voice.channel,
        }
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

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Library {
    pub globals: Globals,
    pub songs: Vec<SongEntry>,
}

impl Library {
    pub fn find(&self, key: &SongKey) -> Option<&SongEntry> {
        self.songs.iter().find(|e| &e.key == key)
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
/// fallen weg.
pub fn restore_mix(voices: &[Voice], saved: &[(VoiceId, VoiceMix)]) -> Vec<VoiceMix> {
    let mut mix = suggest_mix(voices);
    for (m, voice) in mix.iter_mut().zip(voices) {
        let id = VoiceId::of(voice);
        if let Some((_, s)) = saved.iter().find(|(i, _)| *i == id) {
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

/// „zuletzt geübt vor …“: wie lange `then` vor `now` liegt (Unix-Sekunden).
pub fn ago(now: u64, then: u64) -> String {
    let s = now.saturating_sub(then);
    let unit = |n: u64, one: &str, many: &str| {
        if n == 1 {
            format!("vor 1 {one}")
        } else {
            format!("vor {n} {many}")
        }
    };
    const MIN: u64 = 60;
    const HOUR: u64 = 60 * MIN;
    const DAY: u64 = 24 * HOUR;
    match s {
        _ if s < MIN => "gerade eben".into(),
        _ if s < HOUR => unit(s / MIN, "Minute", "Minuten"),
        _ if s < DAY => unit(s / HOUR, "Stunde", "Stunden"),
        _ if s < 2 * DAY => "gestern".into(),
        _ if s < 7 * DAY => unit(s / DAY, "Tag", "Tagen"),
        _ if s < 30 * DAY => unit(s / (7 * DAY), "Woche", "Wochen"),
        _ if s < 365 * DAY => unit(s / (30 * DAY), "Monat", "Monaten"),
        _ => unit(s / (365 * DAY), "Jahr", "Jahren"),
    }
}

// ─────────── JSON ───────────

/// Warum eine Datei nicht gelesen wurde.
#[derive(Debug, Clone, PartialEq)]
pub enum LoadError {
    /// Kein JSON oder ohne Schema.
    Corrupt(String),
    /// Von einer neueren Version (Schema größer als [`SCHEMA`]).
    TooNew(u64),
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LoadError::Corrupt(why) => write!(f, "beschädigt ({why})"),
            LoadError::TooNew(schema) => {
                write!(f, "von einer neueren myPiano-Version (Schema {schema})")
            }
        }
    }
}

fn obj_owned(fields: Vec<(String, Value)>) -> Value {
    Value::Object(fields)
}

fn obj(fields: Vec<(&str, Value)>) -> Value {
    Value::Object(
        fields
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    )
}

/// Auf Millisekunden gerundet (lesbare Datei, keine 17 Nachkommastellen).
fn seconds(x: f64) -> Value {
    Value::Float((x * 1000.0).round() / 1000.0)
}

fn sidebar_json(choice: Option<SidebarChoice>) -> Value {
    match choice {
        None => Value::Null,
        Some(c) => obj(vec![
            ("open", Value::Bool(c.open)),
            ("narrow", Value::Bool(c.narrow)),
        ]),
    }
}

fn entry_json(e: &SongEntry) -> Value {
    let mut fields = vec![
        ("key", Value::String(e.key.0.clone())),
        ("path", Value::String(e.path.to_string_lossy().into_owned())),
        ("title", Value::String(e.title.clone())),
        ("duration_s", seconds(e.duration_s)),
        ("last_opened", Value::Uint(e.last_opened)),
        ("recent", Value::Bool(e.recent)),
    ];
    if let Some(s) = &e.settings {
        fields.push(("speed_pct", Value::Float(f64::from(s.speed_pct))));
        if let Some(span) = s.loop_span {
            fields.push((
                "loop",
                obj(vec![
                    ("start", seconds(span.start)),
                    ("end", seconds(span.end)),
                    ("on", Value::Bool(s.loop_on)),
                ]),
            ));
        }
        fields.push(("position_s", seconds(s.position_s)));
        if let Some(name) = &s.soundfont {
            fields.push(("soundfont", Value::String(name.clone())));
        }
        if let Some(name) = &s.midi_out {
            fields.push(("midi_out", Value::String(name.clone())));
        }
        let voices = s
            .voices
            .iter()
            .map(|(id, m)| {
                obj(vec![
                    ("track", Value::Uint(id.track as u64)),
                    ("channel", Value::Uint(u64::from(id.channel))),
                    ("visible", Value::Bool(m.visible)),
                    ("audible", Value::Bool(m.audible)),
                ])
            })
            .collect();
        fields.push(("voices", Value::Array(voices)));
    }
    obj(fields)
}

/// Die Bibliothek als JSON (eingerückt, von Hand lesbar).
pub fn to_json(lib: &Library) -> String {
    let doc = obj(vec![
        ("schema", Value::Uint(SCHEMA)),
        (
            "globals",
            obj(vec![
                ("note_names", Value::Bool(lib.globals.note_names)),
                ("sidebar", sidebar_json(lib.globals.sidebar)),
                ("play_own_notes", Value::Bool(lib.globals.play_own_notes)),
                (
                    "soundfont",
                    lib.globals
                        .soundfont
                        .clone()
                        .map_or(Value::Null, Value::String),
                ),
                (
                    "midi_out",
                    lib.globals
                        .midi_out
                        .clone()
                        .map_or(Value::Null, Value::String),
                ),
                (
                    "midi_latency_ms",
                    obj_owned(
                        lib.globals
                            .midi_latency_ms
                            .iter()
                            .map(|(n, ms)| (n.clone(), Value::Float(*ms)))
                            .collect(),
                    ),
                ),
                (
                    "keyboard",
                    lib.globals
                        .keyboard
                        .clone()
                        .map_or(Value::Null, Value::String),
                ),
            ]),
        ),
        (
            "songs",
            Value::Array(lib.songs.iter().map(entry_json).collect()),
        ),
    ]);
    // Nur nicht endliche Zahlen scheitern; `seconds` und `speed_pct` sind immer endlich, weil
    // sie aus Uhr und Regler kommen. Zur Sicherheit trotzdem ohne Panic.
    doc.to_string_pretty()
        .unwrap_or_else(|_| format!("{{\"schema\": {SCHEMA}, \"songs\": []}}"))
}

fn get_bool(v: &Value, key: &str, default: bool) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(default)
}

/// Ein nicht leerer Dateiname ohne Pfadanteil (sonst `None`).
fn get_name(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .filter(|n| !n.is_empty() && !n.contains('/') && *n != "." && *n != "..")
        .map(str::to_string)
}

/// Ein nicht leerer Gerätename (Portnamen dürfen alles enthalten, sie werden nie ein Pfad).
fn get_text(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .filter(|n| !n.trim().is_empty())
        .map(str::to_string)
}

/// Latenz-Ausgleich pro Gerät: Objekt Name → ms, unbrauchbare Werte fallen weg, geklemmt auf
/// 0 … [`MAX_LATENCY_MS`].
fn latencies_from(v: Option<&Value>) -> Vec<(String, f64)> {
    let Some(Value::Object(fields)) = v else {
        return Vec::new();
    };
    fields
        .iter()
        .filter(|(n, _)| !n.trim().is_empty())
        .filter_map(|(n, ms)| {
            let ms = ms.as_f64().filter(|x| x.is_finite())?;
            Some((n.clone(), ms.clamp(0.0, MAX_LATENCY_MS)))
        })
        .collect()
}

fn get_f64(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(Value::as_f64).filter(|x| x.is_finite())
}

fn sidebar_from(v: Option<&Value>) -> Option<SidebarChoice> {
    let v = v?;
    Some(SidebarChoice {
        open: v.get("open")?.as_bool()?,
        narrow: v.get("narrow")?.as_bool()?,
    })
}

fn voice_from(v: &Value) -> Option<(VoiceId, VoiceMix)> {
    let track = usize::try_from(v.get("track")?.as_u64()?).ok()?;
    let channel = u8::try_from(v.get("channel")?.as_u64()?).ok()?;
    Some((
        VoiceId { track, channel },
        VoiceMix {
            visible: get_bool(v, "visible", false),
            audible: get_bool(v, "audible", true),
        },
    ))
}

fn settings_from(v: &Value) -> Option<SongSettings> {
    // Ohne Stimmen und Tempo wurde nie etwas gespeichert.
    if v.get("voices").is_none() && v.get("speed_pct").is_none() {
        return None;
    }
    let d = SongSettings::default();
    let lp = v.get("loop");
    let loop_span = lp.and_then(|l| LoopSpan::new(get_f64(l, "start")?, get_f64(l, "end")?));
    Some(SongSettings {
        voices: v
            .get("voices")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(voice_from).collect())
            .unwrap_or_default(),
        speed_pct: get_f64(v, "speed_pct").map_or(d.speed_pct, |x| x as f32),
        loop_span,
        loop_on: loop_span.is_some() && lp.is_some_and(|l| get_bool(l, "on", false)),
        position_s: get_f64(v, "position_s").unwrap_or(0.0).max(0.0),
        soundfont: get_name(v, "soundfont"),
        midi_out: get_text(v, "midi_out"),
    })
}

/// Ein Eintrag braucht Schlüssel und Pfad, alles andere hat einen Standard.
fn entry_from(v: &Value) -> Option<SongEntry> {
    let key = v.get("key")?.as_str()?.to_string();
    let path = PathBuf::from(v.get("path")?.as_str()?);
    let title = v.get("title").and_then(Value::as_str).map_or_else(
        || {
            path.file_stem()
                .map_or_else(|| "Song".into(), |s| s.to_string_lossy().into_owned())
        },
        str::to_string,
    );
    Some(SongEntry {
        key: SongKey(key),
        title,
        duration_s: get_f64(v, "duration_s").unwrap_or(0.0),
        last_opened: v.get("last_opened").and_then(Value::as_u64).unwrap_or(0),
        recent: get_bool(v, "recent", true),
        settings: settings_from(v),
        path,
    })
}

/// Liest eine Bibliothek. Kaputt ist nur, was kein JSON-Objekt mit Schema ist; einzelne
/// unbrauchbare Felder fallen auf ihren Standard, unbrauchbare Einträge (ohne Schlüssel oder
/// Pfad) und doppelte Schlüssel fallen weg.
pub fn from_json(text: &str) -> Result<Library, LoadError> {
    let doc = rune_json::parse_owned(text).map_err(|e| LoadError::Corrupt(e.to_string()))?;
    if doc.as_object().is_none() {
        return Err(LoadError::Corrupt("kein Objekt".into()));
    }
    let schema = doc
        .get("schema")
        .and_then(Value::as_u64)
        .ok_or_else(|| LoadError::Corrupt("Schema fehlt".into()))?;
    if schema > SCHEMA {
        return Err(LoadError::TooNew(schema));
    }
    let globals = doc.get("globals");
    let globals = Globals {
        note_names: globals.is_none_or(|g| get_bool(g, "note_names", true)),
        sidebar: sidebar_from(globals.and_then(|g| g.get("sidebar"))),
        play_own_notes: globals.is_some_and(|g| get_bool(g, "play_own_notes", false)),
        soundfont: globals.and_then(|g| get_name(g, "soundfont")),
        midi_out: globals.and_then(|g| get_text(g, "midi_out")),
        midi_latency_ms: latencies_from(globals.and_then(|g| g.get("midi_latency_ms"))),
        keyboard: globals.and_then(|g| get_text(g, "keyboard")),
    };
    let mut songs: Vec<SongEntry> = Vec::new();
    for e in doc
        .get("songs")
        .and_then(Value::as_array)
        .unwrap_or_default()
        .iter()
        .filter_map(entry_from)
    {
        if !songs.iter().any(|s| s.key == e.key) {
            songs.push(e);
        }
    }
    Ok(Library { globals, songs })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::song::Song;

    const SONG: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/midi/test.mid");
    const FORMAT0: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/midi/test-format0.mid");

    fn key(s: &str) -> SongKey {
        SongKey(s.to_string())
    }

    fn settings() -> SongSettings {
        SongSettings {
            voices: vec![
                (
                    VoiceId {
                        track: 1,
                        channel: 0,
                    },
                    VoiceMix::OFF,
                ),
                (
                    VoiceId {
                        track: 2,
                        channel: 9,
                    },
                    VoiceMix::SHOWN,
                ),
            ],
            speed_pct: 65.0,
            loop_span: LoopSpan::new(4.0, 8.0),
            loop_on: true,
            position_s: 5.25,
            soundfont: Some("Klavier.sf2".into()),
            midi_out: Some("MB PRO.DX".into()),
        }
    }

    #[test]
    fn the_key_is_the_sha256_of_the_content() {
        // Bekannter Testvektor (FIPS 180-2).
        assert_eq!(
            SongKey::of(b"abc").as_str(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let bytes = std::fs::read(SONG).unwrap();
        assert_eq!(SongKey::of(&bytes), SongKey::of(&bytes.clone()));
        assert_ne!(SongKey::of(&bytes), SongKey::of(&bytes[1..]));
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

    /// Alle Felder überstehen den Weg durch JSON.
    #[test]
    fn json_round_trip_keeps_every_field() {
        let mut lib = Library {
            globals: Globals {
                note_names: false,
                sidebar: Some(SidebarChoice {
                    open: false,
                    narrow: true,
                }),
                play_own_notes: true,
                soundfont: Some("GeneralUser-GS.sf2".into()),
                midi_out: Some("MB PRO.DX".into()),
                midi_latency_ms: vec![("MB PRO.DX".into(), 12.5), ("Modul/2".into(), 0.0)],
                keyboard: Some("Digital Piano".into()),
            },
            songs: Vec::new(),
        };
        lib.open(
            &key("aa"),
            Path::new("/Noten/Für Elise.mid"),
            "Für Elise",
            180.5,
            1_797_600_000,
        );
        lib.update(&key("aa"), settings());
        lib.open(
            &key("bb"),
            Path::new("/Noten/neu.mid"),
            "neu",
            3.0,
            1_797_600_100,
        );
        lib.forget_recent(&key("bb"));
        let text = to_json(&lib);
        assert!(text.contains("\"schema\": 1"), "{text}");
        assert_eq!(from_json(&text), Ok(lib));
    }

    #[test]
    fn latency_compensation_is_clamped() {
        let lib = from_json(
            r#"{"schema": 1, "globals": {"midi_latency_ms": {"A": -3, "B": 9000, "C": 7}}}"#,
        )
        .unwrap();
        assert_eq!(
            lib.globals.midi_latency_ms,
            [
                ("A".into(), 0.0),
                ("B".into(), MAX_LATENCY_MS),
                ("C".into(), 7.0)
            ]
        );
    }

    #[test]
    fn broken_and_newer_files_are_errors() {
        assert!(matches!(
            from_json("{\"schema\": 1, "),
            Err(LoadError::Corrupt(_))
        ));
        assert!(matches!(from_json(""), Err(LoadError::Corrupt(_))));
        assert!(matches!(from_json("[1, 2]"), Err(LoadError::Corrupt(_))));
        assert!(matches!(
            from_json("{\"songs\": []}"),
            Err(LoadError::Corrupt(_))
        ));
        assert_eq!(
            from_json("{\"schema\": 7, \"songs\": []}"),
            Err(LoadError::TooNew(7))
        );
        assert_eq!(from_json("{\"schema\": 1}"), Ok(Library::default()));
    }

    /// Einzelne unbrauchbare Felder verwerfen nicht die ganze Datei.
    #[test]
    fn bad_fields_fall_back_to_defaults() {
        let text = r#"{
          "schema": 1,
          "globals": { "note_names": "ja", "sidebar": { "open": 1 }, "play_own_notes": 1,
                       "soundfont": "../../etc/passwd", "midi_out": "  ", "keyboard": 3,
                       "midi_latency_ms": { "A": "x", "": 4 } },
          "songs": [
            { "key": "aa", "path": "/x.mid", "speed_pct": "schnell", "position_s": -4,
              "soundfont": 7,
              "loop": { "start": 8, "end": 4, "on": true },
              "voices": [ { "track": 1, "channel": 300 }, { "track": 2, "channel": 1 } ] },
            { "path": "/ohne-schluessel.mid" },
            { "key": "aa", "path": "/doppelt.mid" }
          ]
        }"#;
        let lib = from_json(text).unwrap();
        assert_eq!(lib.globals, Globals::default());
        assert_eq!(lib.songs.len(), 1);
        let e = &lib.songs[0];
        assert_eq!(e.title, "x");
        assert!(e.recent);
        let s = e.settings.as_ref().unwrap();
        assert_eq!(s.speed_pct, 100.0);
        assert_eq!(s.position_s, 0.0);
        assert_eq!(s.loop_span, None);
        assert!(!s.loop_on);
        assert_eq!(s.soundfont, None, "kein Name");
        assert_eq!(s.midi_out, None);
        assert_eq!(
            s.voices,
            vec![(
                VoiceId {
                    track: 2,
                    channel: 1
                },
                VoiceMix::HEARD
            )]
        );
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
        };
        let saved = vec![
            (
                VoiceId {
                    track: 99,
                    channel: 3,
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
    fn ago_reads_like_german() {
        let now = 100_000_000;
        assert_eq!(ago(now, now - 5), "gerade eben");
        assert_eq!(ago(now, now - 60), "vor 1 Minute");
        assert_eq!(ago(now, now - 59 * 60), "vor 59 Minuten");
        assert_eq!(ago(now, now - 3600), "vor 1 Stunde");
        assert_eq!(ago(now, now - 5 * 3600), "vor 5 Stunden");
        assert_eq!(ago(now, now - 30 * 3600), "gestern");
        assert_eq!(ago(now, now - 3 * 86_400), "vor 3 Tagen");
        assert_eq!(ago(now, now - 7 * 86_400), "vor 1 Woche");
        assert_eq!(ago(now, now - 20 * 86_400), "vor 2 Wochen");
        assert_eq!(ago(now, now - 40 * 86_400), "vor 1 Monat");
        assert_eq!(ago(now, now - 400 * 86_400), "vor 1 Jahr");
        assert_eq!(ago(now, now + 100), "gerade eben", "Uhr zurückgestellt");
    }
}
