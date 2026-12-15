//! The Capture page: folder, file name, toast, adjusting, and the keys in
//! the selection overlay.

use super::keybutton::KeyButton;
use super::{Page, Write, grid, heading, hint, label, path_row, switch, tilde};
use crate::config::{Capture, toml_string};
use gtk::prelude::*;

/// (config key, label, what it does)
const KEYS: [(&str, &str, &str); 7] = [
    (
        "capture",
        "Capture",
        "What the command does (Print: save and copy)",
    ),
    ("copy", "Copy", "Copy only"),
    ("save", "Save", "Save, with the toast"),
    ("pin", "Pin", "Pin it on screen where it was"),
    ("edit", "Edit", "Save and open the editor"),
    ("text", "OCR", "Read the text and copy it"),
    ("cancel", "Cancel", "Close without capturing"),
];

pub fn page(window: &gtk::Window, c: &Capture) -> Page {
    let g = grid();
    let mut row = 0;

    let (folder_row, folder) = path_row(window, &tilde(&c.folder), true);
    g.attach(&label("Save to"), 0, row, 1, 1);
    g.attach(&folder_row, 1, row, 1, 1);
    row += 1;

    let name = gtk::Entry::new();
    name.set_text(&c.file_name);
    name.set_tooltip_text(Some("strftime codes work: %Y-%m-%d_%H-%M-%S"));
    g.attach(&label("File name"), 0, row, 1, 1);
    g.attach(&name, 1, row, 1, 1);
    row += 1;

    let notify = switch(c.notify);
    g.attach(&label("Toast when saved"), 0, row, 1, 1);
    g.attach(&notify, 1, row, 1, 1);
    row += 1;
    g.attach(&hint("It has Edit, Open, and Pin."), 1, row, 1, 1);
    row += 1;

    let adjust = switch(c.adjust);
    g.attach(&label("Adjust the region"), 0, row, 1, 1);
    g.attach(&adjust, 1, row, 1, 1);
    row += 1;
    g.attach(
        &hint("The region stays up to move or resize until a key or a button finishes. Off: captures when you let go."),
        1,
        row,
        1,
        1,
    );
    row += 1;

    g.attach(&heading("Keys in the selection"), 0, row, 2, 1);
    row += 1;
    let current = [
        &c.keys.capture,
        &c.keys.copy,
        &c.keys.save,
        &c.keys.pin,
        &c.keys.edit,
        &c.keys.text,
        &c.keys.cancel,
    ];
    let mut buttons = Vec::new();
    for ((key, title, what), value) in KEYS.iter().zip(current) {
        let b = KeyButton::new(value);
        b.button
            .set_tooltip_text(Some(&format!("{what}. Click, then press the new key.")));
        g.attach(&label(title), 0, row, 1, 1);
        g.attach(&b.button, 1, row, 1, 1);
        row += 1;
        buttons.push((*key, b));
    }
    g.attach(
        &hint(
            "Click a key, then press the new one. Arrows move the region, Shift+arrows resize it.",
        ),
        0,
        row,
        2,
        1,
    );

    let collect = Box::new(move || {
        let dir = folder.text().trim().to_string();
        if !(dir.starts_with('/') || dir == "~" || dir.starts_with("~/")) {
            return Err("Capture: use a full folder path, like ~/Pictures/Screenshots.".into());
        }
        let file = name.text().trim().to_string();
        if !crate::config::file_name_ok(&file) {
            return Err(format!(
                "Capture: the file name {}.",
                crate::config::FILE_NAME_RULE
            ));
        }
        let values: Vec<(&'static str, String)> =
            buttons.iter().map(|(k, b)| (*k, b.value())).collect();
        for (i, (k, v)) in values.iter().enumerate() {
            if let Some((other, _)) = values[..i].iter().find(|(_, w)| w == v) {
                return Err(format!("Capture: {other} and {k} both use {v}."));
            }
        }
        let flag = |b: bool| b.to_string();
        let mut w = vec![
            Write::new("capture", "folder", toml_string(&dir)),
            Write::new("capture", "file-name", toml_string(&file)),
            Write::new("capture", "notify", flag(notify.is_active())),
            Write::new("capture", "adjust", flag(adjust.is_active())),
        ];
        for (k, v) in values {
            w.push(Write::new("capture.keys", k, toml_string(&v)));
        }
        Ok(w)
    });
    Page {
        name: "capture",
        title: "Capture",
        widget: g.upcast(),
        collect,
        saved: Box::new(|| {}),
    }
}
