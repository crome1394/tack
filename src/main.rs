//! Tack: a screenshot editor and screen pins for Wayland.
//!
//!   tack -f shot.png [satty-style flags]   edit an image
//!   tack pin shot.png [more.png…]          pin images to the screen
//!   tack capture [smart|region|screen|last] [both|copy|save|edit|pin]

mod capture;
mod cli;
mod clipboard;
mod config;
mod editor;
mod image_io;
mod notify;
mod pin;
mod runtime;

use clap::Parser;
use std::process::ExitCode;

fn main() -> ExitCode {
    let cli = cli::Cli::parse();
    match cli.command {
        Some(cli::Command::Pin { files, at }) => pin::run(files, at),
        Some(cli::Command::Capture { mode, action }) => capture::run(&cli, mode, action),
        Some(cli::Command::Toast { ref file }) => capture::toast(file),
        None => editor::run(&cli),
    }
}
