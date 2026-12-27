//! Adapter midir (CoreMIDI), Ausgang: ein MIDI-Ausgang als [`MidiPort`].

use crate::midi_out::MidiPort;

/// midir-Ausgang (CoreMIDI).
struct MidirPort(midir::MidiOutputConnection);

impl MidiPort for MidirPort {
    fn send(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.0.send(bytes).map_err(|e| e.to_string())
    }
}

/// Öffnet den MIDI-Ausgang mit diesem Namen.
pub fn open_port(name: &str) -> Result<Box<dyn MidiPort>, String> {
    let out = midir::MidiOutput::new("myPiano")
        .map_err(|e| format!("{}: {e}", crate::platform::MIDI_API))?;
    let t = &crate::i18n::current().errors;
    let port = out
        .ports()
        .into_iter()
        .find(|p| out.port_name(p).is_ok_and(|n| n == name))
        .ok_or_else(|| (t.output_not_found)(name))?;
    let conn = out
        .connect(&port, "myPiano")
        .map_err(|e| (t.output_failed)(name, &e.to_string()))?;
    Ok(Box::new(MidirPort(conn)))
}
