//! Adapter: verbinden die reine Logik mit echter Technik (Audiogerät, Synthesizer, …).

pub mod app_files;
#[cfg(target_os = "ios")]
pub mod audio_session;
pub mod cpal_output;
pub mod font_level;
pub mod library_file;
pub mod midir_in;
pub mod midir_out;
pub mod offline;
pub mod soundfont_dir;
pub mod soundfont_synth;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_loudness;
