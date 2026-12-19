//! Adapter: verbinden die reine Logik mit echter Technik (Audiogerät, Synthesizer, …).

pub mod cpal_output;
pub mod soundfont_synth;

#[cfg(test)]
mod tests;
