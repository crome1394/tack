//! Tack: a screenshot editor and screen pins for Wayland.
//!
//!   tack -f shot.png [satty-style flags]   edit an image
//!   tack pin shot.png [more.png…]          pin images to the screen
//!   tack capture [smart|region|window|screen|last] [both|copy|save|edit|pin|text]
//!   tack ocr [region|smart]                read a region's text and copy it
//!   tack settings [editor|capture|ocr]     the settings window
//!   tack doctor                            what capture can use here
//!   tack config get | set KEY VALUE…       capture and OCR settings as JSON

mod capture;
mod cli;
mod clipboard;
mod config;
mod config_cmd;
mod editor;
mod image_io;
mod keys;
mod notify;
mod pin;
mod runtime;
mod settings;

use clap::Parser;
use std::process::ExitCode;

fn main() -> ExitCode {
    let cli = cli::Cli::parse();
    match cli.command {
        Some(cli::Command::Pin { files, at }) => pin::run(files, at),
        Some(cli::Command::Capture { mode, action }) => capture::run(&cli, mode, action),
        Some(cli::Command::Ocr { mode }) => capture::run(&cli, mode, cli::CaptureAction::Text),
        Some(cli::Command::Toast { ref file }) => capture::toast(file),
        Some(cli::Command::Doctor) => capture::doctor::run(&cli),
        Some(cli::Command::Keys { action }) => keys::run(action),
        Some(cli::Command::Settings { ref page }) => settings::run(&cli, page),
        Some(cli::Command::Config { ref action }) => match action {
            cli::ConfigAction::Get => config_cmd::get(&cli),
            cli::ConfigAction::Set { pairs } => config_cmd::set(&cli, pairs),
        },
        None => editor::run(&cli),
    }
}
