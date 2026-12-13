//! Extras on Hyprland, through hyprctl: the windows a click snaps to, the
//! focused monitor, and keeping a software cursor out of the grab. Every
//! call is optional: off Hyprland, or if hyprctl fails, capture still works.

use super::select::Rect;
use crate::clipboard::find_program;
use serde_json::Value;
use std::collections::HashSet;
use std::process::{Command, Stdio};

pub fn active() -> bool {
    std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() && find_program("hyprctl").is_some()
}

fn hyprctl(args: &[&str]) -> Option<String> {
    let out = Command::new("hyprctl")
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn json(what: &str) -> Option<Value> {
    serde_json::from_str(&hyprctl(&["-j", what])?).ok()
}

/// Windows on the workspaces shown now, in global logical pixels.
pub fn window_rects() -> Vec<Rect> {
    let Some(monitors) = json("monitors") else {
        return Vec::new();
    };
    let mut shown = HashSet::new();
    for m in monitors.as_array().into_iter().flatten() {
        for key in ["activeWorkspace", "specialWorkspace"] {
            if let Some(id) = m[key]["id"].as_i64().filter(|id| *id != 0) {
                shown.insert(id);
            }
        }
    }
    let Some(clients) = json("clients") else {
        return Vec::new();
    };
    clients
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["hidden"].as_bool() != Some(true) && c["mapped"].as_bool() != Some(false))
        .filter(|c| {
            c["workspace"]["id"]
                .as_i64()
                .is_some_and(|id| shown.contains(&id))
        })
        .filter_map(|c| {
            let at = c["at"].as_array()?;
            let size = c["size"].as_array()?;
            Some(Rect::new(
                at.first()?.as_f64()?,
                at.get(1)?.as_f64()?,
                size.first()?.as_f64()?,
                size.get(1)?.as_f64()?,
            ))
        })
        .filter(|r| r.w > 0.0 && r.h > 0.0)
        .collect()
}

/// The focused monitor's connector name, e.g. DP-1.
pub fn focused_monitor() -> Option<String> {
    json("monitors")?
        .as_array()?
        .iter()
        .find(|m| m["focused"].as_bool() == Some(true))?["name"]
        .as_str()
        .map(str::to_string)
}

/// While this lives, Hyprland uses a hardware cursor, so a software cursor
/// (some GPUs) is not baked into the grab. Dropping it puts the old
/// setting back.
pub struct HardwareCursor(Option<i64>);

impl HardwareCursor {
    pub fn on() -> HardwareCursor {
        let old = json("getoption cursor:no_hardware_cursors").and_then(|v| v["int"].as_i64());
        if old.is_some_and(|v| v != 0) {
            set_no_hardware_cursors(0);
            // Let a frame with the new cursor reach the screen.
            std::thread::sleep(std::time::Duration::from_millis(30));
            HardwareCursor(old)
        } else {
            HardwareCursor(None)
        }
    }
}

impl Drop for HardwareCursor {
    fn drop(&mut self) {
        if let Some(v) = self.0 {
            set_no_hardware_cursors(v);
        }
    }
}

fn set_no_hardware_cursors(v: i64) {
    // Lua configs take hl.config; older Hyprland takes keyword.
    let lua = format!("hl.config({{ cursor = {{ no_hardware_cursors = {v} }} }})");
    let ok =
        hyprctl(&["eval", &lua]).is_some_and(|out| out.trim() == "ok" || out.trim().is_empty());
    if !ok {
        let _ = hyprctl(&["keyword", "cursor:no_hardware_cursors", &v.to_string()]);
    }
}
