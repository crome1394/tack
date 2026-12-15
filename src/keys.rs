//! `tack keys`: the capture keys for this desktop. The keys and the COSMIC
//! file edits live in `keybinds.sh`, which the installer also uses; it is
//! installed next to the program, in `PREFIX/share/tack`.

use crate::cli::KeysAction;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

pub fn run(action: KeysAction) -> ExitCode {
    let Ok(tack) = std::env::current_exe() else {
        eprintln!("tack: can't tell where tack is installed");
        return ExitCode::FAILURE;
    };
    let Some(script) = script(&tack) else {
        eprintln!(
            "tack: keybinds.sh isn't installed next to tack (looked in {}); reinstall Tack",
            share_dir(&tack).display()
        );
        return ExitCode::FAILURE;
    };
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let hyprland =
        desktop.contains("Hyprland") || std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some();
    let cosmic = desktop.contains("COSMIC");
    let ok = match action {
        KeysAction::Show if hyprland => show_hyprland(&script, &tack),
        KeysAction::Show => show(&script, &tack, &desktop),
        KeysAction::Add if cosmic => cosmic_add(&script, &tack),
        KeysAction::Add => {
            eprintln!(
                "tack: 'tack keys add' writes COSMIC's shortcuts only; run 'tack keys' for how to bind them here"
            );
            false
        }
        KeysAction::Remove => cosmic_remove(&script),
    };
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// `PREFIX/share/tack` for a program in `PREFIX/bin`.
fn share_dir(tack: &Path) -> PathBuf {
    let prefix = tack
        .parent()
        .and_then(Path::parent)
        .unwrap_or(Path::new("/usr"));
    prefix.join("share/tack")
}

fn script(tack: &Path) -> Option<PathBuf> {
    let installed = share_dir(tack).join("keybinds.sh");
    // A build run from the source tree: target/release/tack.
    let source = tack
        .ancestors()
        .nth(3)
        .map(|root| root.join("scripts/keybinds.sh"));
    [Some(installed), source]
        .into_iter()
        .flatten()
        .find(|p| p.is_file())
}

fn output(script: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new(script).args(args).output().ok()?;
    if !out.status.success() {
        eprint!("{}", String::from_utf8_lossy(&out.stderr));
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The keys as (keys, arguments, what) rows.
fn list(script: &Path) -> Option<Vec<(String, String, String)>> {
    let text = output(script, &["list"])?;
    Some(
        text.lines()
            .filter_map(|line| {
                let mut f = line.splitn(4, '|');
                let (mods, key, args, what) = (f.next()?, f.next()?, f.next()?, f.next()?);
                let combo = mods
                    .split_whitespace()
                    .chain([key])
                    .collect::<Vec<_>>()
                    .join("+");
                Some((combo, args.to_string(), what.to_string()))
            })
            .collect(),
    )
}

fn show(script: &Path, tack: &Path, desktop: &str) -> bool {
    let Some(keys) = list(script) else {
        return false;
    };
    for (combo, args, what) in &keys {
        println!("{combo:<20} {} {args:<22} {what}", tack.display());
    }
    println!();
    let how = if desktop.contains("COSMIC") {
        "COSMIC: 'tack keys add' adds them (Print then replaces COSMIC's screenshot tool);\n\
         change them in Settings > Input Devices > Keyboard > Keyboard shortcuts."
    } else if desktop.contains("GNOME") {
        "GNOME: add them in Settings > Keyboard > View and Customize Shortcuts > Custom\n\
         Shortcuts. Print is GNOME's screenshot key: remove it under Screenshots first."
    } else if desktop.contains("KDE") {
        "KDE Plasma: add them in System Settings > Keyboard > Shortcuts > Add New >\n\
         Command or Script. Print belongs to Spectacle until you clear it there."
    } else {
        "Bind these commands in your desktop's keyboard settings."
    };
    println!("{how}");
    true
}

fn show_hyprland(script: &Path, tack: &Path) -> bool {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_default();
    let style = if config.join("hypr/hyprland.lua").is_file() {
        "lua"
    } else {
        "conf"
    };
    let Some(text) = output(script, &["hyprland", &tack.to_string_lossy(), style]) else {
        return false;
    };
    println!("Add these to your Hyprland config:\n");
    print!("{text}");
    true
}

fn cosmic_dir() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(config.join("cosmic/com.system76.CosmicSettings.Shortcuts"))
}

fn cosmic_add(script: &Path, tack: &Path) -> bool {
    let Some(dir) = cosmic_dir() else {
        return false;
    };
    let version = output(script, &["cosmic-version"]).unwrap_or_default();
    if version.trim() != "v1" {
        eprintln!(
            "tack: this COSMIC keeps shortcuts in a newer format ({}) than Tack knows (v1);\n\
             add them in Settings > Input Devices > Keyboard > Keyboard shortcuts > Custom",
            version.trim()
        );
        return false;
    }
    let file = dir.join("v1/custom");
    let Some(text) = output(
        script,
        &[
            "cosmic-add",
            &file.to_string_lossy(),
            &tack.to_string_lossy(),
        ],
    ) else {
        return false;
    };
    for line in text.lines() {
        println!(
            "{}",
            line.replace("skipped ", "already bound, left alone: ")
        );
    }
    println!(
        "Added to {}. Change or remove them in Settings > Input Devices > Keyboard > Keyboard shortcuts.",
        file.display()
    );
    true
}

fn cosmic_remove(script: &Path) -> bool {
    let Some(dir) = cosmic_dir() else {
        return false;
    };
    let Ok(entries) = std::fs::read_dir(&dir) else {
        println!("No COSMIC shortcuts here.");
        return true;
    };
    let mut ok = true;
    for entry in entries.flatten() {
        let file = entry.path().join("custom");
        if file.is_file()
            && std::fs::read_to_string(&file).is_ok_and(|t| t.contains("// tack: begin"))
        {
            ok &= output(script, &["cosmic-remove", &file.to_string_lossy()]).is_some();
            println!(
                "Removed Tack's keys from {} (backup: custom.bak)",
                file.display()
            );
        }
    }
    ok
}
