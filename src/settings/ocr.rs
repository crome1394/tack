//! The OCR page: languages, copying, the toast, and a program for the text.

use super::{Page, Write, grid, heading, hint, label, path_row, switch};
use crate::clipboard::find_program;
use crate::config::{Ocr, ocr_lang_ok, program_ok, toml_string};
use gtk::prelude::*;
use std::process::{Command, Stdio};

const NAMES: [(&str, &str); 24] = [
    ("eng", "English"),
    ("deu", "German"),
    ("fra", "French"),
    ("spa", "Spanish"),
    ("ita", "Italian"),
    ("por", "Portuguese"),
    ("nld", "Dutch"),
    ("eus", "Basque"),
    ("cat", "Catalan"),
    ("pol", "Polish"),
    ("rus", "Russian"),
    ("ukr", "Ukrainian"),
    ("tur", "Turkish"),
    ("swe", "Swedish"),
    ("nor", "Norwegian"),
    ("dan", "Danish"),
    ("fin", "Finnish"),
    ("ces", "Czech"),
    ("ell", "Greek"),
    ("heb", "Hebrew"),
    ("ara", "Arabic"),
    ("jpn", "Japanese"),
    ("kor", "Korean"),
    ("chi_sim", "Chinese (simplified)"),
];

fn lang_name(code: &str) -> String {
    NAMES
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, n)| n.to_string())
        .unwrap_or_else(|| code.to_string())
}

/// Installed tesseract languages, without osd (page layout data).
fn installed() -> Vec<String> {
    let Ok(out) = Command::new("tesseract")
        .arg("--list-langs")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .skip(1)
        .map(str::trim)
        .filter(|c| *c != "osd" && ocr_lang_ok(c))
        .map(str::to_string)
        .collect()
}

/// How to install a package on this system.
fn install_hint(arch: &str, apt: &str) -> String {
    if find_program("pacman").is_some() {
        format!("sudo pacman -S {arch}")
    } else {
        format!("sudo apt install {apt}")
    }
}

pub fn page(window: &gtk::Window, o: &Ocr) -> Page {
    let g = grid();
    let mut row = 0;

    let have = find_program("tesseract").is_some();
    if !have {
        let l = hint(&format!(
            "tesseract is not installed, so OCR is off. Install it with: {}",
            install_hint("tesseract tesseract-data-eng", "tesseract-ocr")
        ));
        l.remove_css_class("dim-label");
        l.add_css_class("error");
        g.attach(&l, 0, row, 2, 1);
        row += 1;
    }

    // Installed languages, plus any chosen one that is missing.
    let chosen: Vec<String> = o.lang.split('+').map(str::to_string).collect();
    let mut langs = installed();
    for c in &chosen {
        if !langs.contains(c) {
            langs.push(c.clone());
        }
    }
    let installed_now = installed();
    let flow = gtk::FlowBox::new();
    flow.set_selection_mode(gtk::SelectionMode::None);
    flow.set_max_children_per_line(4);
    flow.set_column_spacing(6);
    let mut checks = Vec::new();
    for code in &langs {
        let mut text = lang_name(code);
        if have && !installed_now.contains(code) {
            text.push_str(" (missing)");
        }
        let check = gtk::CheckButton::with_label(&text);
        check.set_active(chosen.contains(code));
        check.set_tooltip_text(Some(&format!("Code {code}")));
        flow.insert(&check, -1);
        checks.push((code.clone(), check));
    }
    g.attach(&label("Languages"), 0, row, 1, 1);
    g.attach(&flow, 1, row, 1, 1);
    row += 1;
    g.attach(
        &hint(&format!(
            "Pick several for mixed text; fewer is faster. More: {}",
            install_hint("tesseract-data-<code>", "tesseract-ocr-<code>")
        )),
        1,
        row,
        1,
        1,
    );
    row += 1;

    let copy = switch(o.copy);
    g.attach(&label("Copy the text"), 0, row, 1, 1);
    g.attach(&copy, 1, row, 1, 1);
    row += 1;

    let notify = switch(o.notify);
    g.attach(&label("Toast with the text"), 0, row, 1, 1);
    g.attach(&notify, 1, row, 1, 1);
    row += 1;

    g.attach(&heading("Then run"), 0, row, 2, 1);
    row += 1;
    let (cmd_row, command) = path_row(window, o.command.as_deref().unwrap_or(""), false);
    command.set_placeholder_text(Some("Optional: a program that gets the text"));
    g.attach(&label("Program"), 0, row, 1, 1);
    g.attach(&cmd_row, 1, row, 1, 1);
    row += 1;
    g.attach(
        &hint("The text arrives on its standard input. One program name or path, no arguments: put arguments in a small script."),
        1,
        row,
        1,
        1,
    );

    let collect = Box::new(move || {
        let picked: Vec<&str> = checks
            .iter()
            .filter(|(_, c)| c.is_active())
            .map(|(code, _)| code.as_str())
            .collect();
        if picked.is_empty() {
            return Err("OCR: pick at least one language.".into());
        }
        let program = command.text().trim().to_string();
        if !program.is_empty() && !program_ok(&program) {
            return Err("OCR: the program must be one name or path, with no arguments.".into());
        }
        Ok(vec![
            Write::new("ocr", "lang", toml_string(&picked.join("+"))),
            Write::new("ocr", "copy", copy.is_active().to_string()),
            Write::new("ocr", "notify", notify.is_active().to_string()),
            Write::new("ocr", "command", toml_string(&program)),
        ])
    });
    Page {
        name: "ocr",
        title: "OCR",
        widget: g.upcast(),
        collect,
        saved: Box::new(|| {}),
    }
}
