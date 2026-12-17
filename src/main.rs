#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod audio_check;
pub mod backup;
pub mod catalog;
mod desktop;
pub mod family;
pub mod gallery;
pub mod library;
pub mod local_edit;
pub mod lyrics;
pub mod paths;
mod player;
pub mod publish;
mod queue;
pub mod settings;
pub mod suno;

fn library_path() -> std::io::Result<std::path::PathBuf> {
    let root = paths::root()?;
    paths::prepare(&root)?;
    Ok(root)
}
fn main() {
    desktop::run();
}
