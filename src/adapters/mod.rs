//! Adapter: verbinden die reine Logik mit echter Technik (Audiogerät, Synthesizer, …).

pub mod cpal_output;
pub mod midir_in;
pub mod midir_out;
pub mod soundfont_synth;

#[cfg(test)]
mod tests;
