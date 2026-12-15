//! `tack config get` and `tack config set`: the capture and OCR settings
//! for other programs, such as the Quickshell bar's Capture tab. `get`
//! prints JSON. `set` takes KEY VALUE pairs, checks every one, and writes
//! them like the settings window does (line by line, atomically); if any
//! pair is refused, nothing is written.

use crate::capture::keys;
use crate::cli::Cli;
use crate::config::{self, ocr_lang_ok, program_ok, toml_string};
use crate::settings::{self, tilde};
use serde_json::json;
use std::process::ExitCode;

/// The shape of `tack config get`. See get().
pub const FORMAT: u32 = 1;

const KEY_NAMES: [&str; 7] = ["capture", "copy", "save", "pin", "edit", "text", "cancel"];

pub fn get(cli: &Cli) -> ExitCode {
    let path = settings::config_path(cli);
    let c = config::capture(&path);
    let o = config::ocr(&path);
    let k = &c.keys;
    // FORMAT goes up only when a field changes meaning or goes away, so a
    // reader can refuse what it would misread. New fields don't change it.
    let out = json!({
        "format": FORMAT,
        "path": path.display().to_string(),
        "capture": {
            "folder": tilde(&c.folder),
            "file-name": c.file_name,
            "notify": c.notify,
            "adjust": c.adjust,
            "keys": {
                "capture": k.capture, "copy": k.copy, "save": k.save, "pin": k.pin,
                "edit": k.edit, "text": k.text, "cancel": k.cancel,
            },
        },
        "ocr": {
            "lang": o.lang,
            "copy": o.copy,
            "notify": o.notify,
            "command": o.command.as_deref().map(|p| tilde(std::path::Path::new(p))).unwrap_or_default(),
        },
    });
    println!("{out}");
    ExitCode::SUCCESS
}

/// One checked pair: the table, the key in it, and the TOML value.
type Pair = (&'static str, String, String);

fn bool_value(name: &str, v: &str) -> Result<String, String> {
    match v {
        "true" | "1" | "on" => Ok("true".into()),
        "false" | "0" | "off" => Ok("false".into()),
        _ => Err(format!("{name}: expected true or false, got {v:?}")),
    }
}

/// Checks one KEY VALUE pair.
fn check(name: &str, v: &str) -> Result<Pair, String> {
    let v = v.trim();
    let pair = |table: &'static str, key: &str, value: String| Ok((table, key.to_string(), value));
    match name {
        "capture.folder" => {
            if v.starts_with('/') || v == "~" || v.starts_with("~/") {
                pair("capture", "folder", toml_string(v))
            } else {
                Err(format!(
                    "{name}: use a full path, like ~/Pictures/Screenshots"
                ))
            }
        }
        "capture.file-name" => {
            if !crate::config::file_name_ok(v) {
                Err(format!("{name}: {}", crate::config::FILE_NAME_RULE))
            } else {
                pair("capture", "file-name", toml_string(v))
            }
        }
        "capture.notify" | "capture.adjust" | "ocr.copy" | "ocr.notify" => {
            let (table, key) = name.split_once('.').expect("has a dot");
            let table = if table == "ocr" { "ocr" } else { "capture" };
            pair(table, key, bool_value(name, v)?)
        }
        "ocr.lang" => {
            if ocr_lang_ok(v) {
                pair("ocr", "lang", toml_string(v))
            } else {
                Err(format!("{name}: language codes joined by +, like eng+deu"))
            }
        }
        "ocr.command" => {
            if v.is_empty() || program_ok(v) {
                pair("ocr", "command", toml_string(v))
            } else {
                Err(format!("{name}: one program name or path, no arguments"))
            }
        }
        _ => match name.strip_prefix("capture.keys.") {
            Some(key) if KEY_NAMES.contains(&key) => match keys::parse(v) {
                Some(k) => pair("capture.keys", key, toml_string(&k.text)),
                None => Err(format!("{name}: {v:?} is not a key Tack understands")),
            },
            _ => Err(format!("unknown setting: {name}")),
        },
    }
}

/// Checks every pair; the first problem wins.
fn check_all(args: &[String]) -> Result<Vec<Pair>, String> {
    if args.is_empty() || !args.len().is_multiple_of(2) {
        return Err("give KEY VALUE pairs, like capture.keys.pin P".into());
    }
    let pairs = args
        .chunks(2)
        .map(|kv| check(&kv[0], &kv[1]))
        .collect::<Result<Vec<_>, _>>()?;
    // Two overlay actions on one key would hide one of them.
    let keys: Vec<(&str, &str)> = pairs
        .iter()
        .filter(|(t, _, _)| *t == "capture.keys")
        .map(|(_, k, v)| (k.as_str(), v.as_str()))
        .collect();
    for (i, (k, v)) in keys.iter().enumerate() {
        if let Some((other, _)) = keys[..i].iter().find(|(_, w)| w == v) {
            return Err(format!("capture.keys: {other} and {k} both use {v}"));
        }
    }
    Ok(pairs)
}

pub fn set(cli: &Cli, args: &[String]) -> ExitCode {
    let pairs = match check_all(args) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("tack: {e}");
            return ExitCode::from(2);
        }
    };
    let path = settings::config_path(cli);
    // A fixed order, so a new [capture] lands before [capture.keys].
    let tables: Vec<&str> = ["capture", "capture.keys", "ocr"]
        .into_iter()
        .filter(|t| pairs.iter().any(|(p, _, _)| p == t))
        .collect();
    for table in tables {
        let these: Vec<(&str, String)> = pairs
            .iter()
            .filter(|(t, _, _)| *t == table)
            .map(|(_, k, v)| (k.as_str(), v.clone()))
            .collect();
        if let Err(e) = config::set_keys(&path, table, &these) {
            eprintln!("tack: {e}");
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn good_pairs_become_toml() {
        let p = check_all(&args(&[
            "capture.keys.pin",
            "p",
            "capture.adjust",
            "off",
            "ocr.lang",
            "eng+deu",
            "capture.folder",
            "~/Shots",
        ]))
        .unwrap();
        assert_eq!(p[0], ("capture.keys", "pin".into(), "\"P\"".into()));
        assert_eq!(p[1], ("capture", "adjust".into(), "false".into()));
        assert_eq!(p[2], ("ocr", "lang".into(), "\"eng+deu\"".into()));
        assert_eq!(p[3].0, "capture");
    }

    #[test]
    fn bad_pairs_are_refused() {
        for bad in [
            &["capture.keys.pin"][..],
            &["capture.keys.fly", "P"],
            &["capture.keys.pin", "Hyper+P"],
            &["capture.folder", "Pictures"],
            &["ocr.lang", "eng;rm"],
            &["ocr.command", "rm -rf /"],
            &["capture.notify", "maybe"],
            &["capture.keys.pin", "P", "capture.keys.copy", "p"],
        ] {
            assert!(check_all(&args(bad)).is_err(), "{bad:?}");
        }
        assert!(check_all(&args(&["ocr.command", ""])).is_ok());
    }
}
