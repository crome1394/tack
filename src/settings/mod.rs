//! The settings window: Editor, Capture, and OCR pages. Save checks every
//! page, then writes the changed tables of the config file line by line,
//! so comments and other keys stay as they are.
//!
//! It opens from the editor's gear, or on its own with `tack settings`
//! (for desktops without the Quickshell bar, such as COSMIC).

mod capture;
mod general;
mod keybutton;
mod ocr;

use crate::cli::Cli;
use crate::config::{self, Settings, StartView};
use crate::editor::state::Editor;
use gtk::{gdk, gio, glib, prelude::*};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::rc::Rc;

pub const APP_ID: &str = "io.github.crome1394.Tack.Settings";

/// One key to write: `[table] key = value` (value already in TOML form).
pub struct Write {
    pub table: &'static str,
    pub key: &'static str,
    pub value: String,
}

impl Write {
    fn new(table: &'static str, key: &'static str, value: String) -> Write {
        Write { table, key, value }
    }
}

/// A page: its widget, what Save writes (or why it can't), and what to do
/// after a save.
pub struct Page {
    pub name: &'static str,
    pub title: &'static str,
    pub widget: gtk::Widget,
    pub collect: Box<dyn Fn() -> Result<Vec<Write>, String>>,
    pub saved: Box<dyn Fn()>,
}

/// The open editor, so a save applies to it at once.
pub struct EditorHook {
    pub editor: Rc<RefCell<Editor>>,
    /// Redraws and resets the view.
    pub apply: Rc<dyn Fn(StartView)>,
}

/// `tack settings [page]`: the window on its own.
pub fn run(cli: &Cli, page: &str) -> ExitCode {
    let path = config_path(cli);
    let app = gtk::Application::builder().application_id(APP_ID).build();
    let page = page.to_string();
    app.connect_activate(move |app| {
        if let Some(w) = app.active_window() {
            w.present();
            return;
        }
        open(None, Some(app), &path, None, &page);
    });
    let status = app.run_with_args(&["tack"]);
    if status == glib::ExitCode::SUCCESS {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

pub fn config_path(cli: &Cli) -> PathBuf {
    cli.config
        .clone()
        .unwrap_or_else(|| config::config_dir().join("config.toml"))
}

/// Opens the window. With a parent it is modal over it.
pub fn open(
    parent: Option<&gtk::Window>,
    app: Option<&gtk::Application>,
    path: &Path,
    hook: Option<EditorHook>,
    first_page: &str,
) {
    let window = gtk::Window::builder()
        .title("Tack settings")
        .resizable(false)
        .build();
    if let Some(p) = parent {
        window.set_transient_for(Some(p));
        window.set_modal(true);
    }
    if let Some(app) = app {
        window.set_application(Some(app));
    }

    let settings = Settings::load(&Cli {
        config: Some(path.to_path_buf()),
        ..Default::default()
    });
    let pages = vec![
        general::page(&settings, hook),
        capture::page(&window, &config::capture(path)),
        ocr::page(&window, &config::ocr(path)),
    ];

    let stack = gtk::Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    stack.set_vhomogeneous(false);
    stack.set_hhomogeneous(true);
    for p in &pages {
        stack.add_titled(&p.widget, Some(p.name), p.title);
    }
    if stack.child_by_name(first_page).is_some() {
        stack.set_visible_child_name(first_page);
    }
    let switcher = gtk::StackSwitcher::new();
    switcher.set_stack(Some(&stack));
    switcher.set_halign(gtk::Align::Center);

    let error = gtk::Label::new(None);
    error.add_css_class("error");
    error.set_wrap(true);
    error.set_max_width_chars(50);
    error.set_xalign(0.0);
    error.set_visible(false);

    let cancel = gtk::Button::with_label("Cancel");
    let save = gtk::Button::with_label("Save");
    save.add_css_class("suggested-action");
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_halign(gtk::Align::End);
    buttons.append(&cancel);
    buttons.append(&save);

    let body = gtk::Box::new(gtk::Orientation::Vertical, 14);
    body.set_margin_top(14);
    body.set_margin_bottom(16);
    body.set_margin_start(18);
    body.set_margin_end(18);
    // Natural size, but able to shrink when the compositor gives less
    // room than the tallest page wants.
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .propagate_natural_width(true)
        .min_content_height(200)
        .vexpand(true)
        .child(&stack)
        .build();
    body.append(&switcher);
    body.append(&scroll);
    body.append(&error);
    body.append(&buttons);
    window.set_child(Some(&body));

    {
        let window = window.clone();
        cancel.connect_clicked(move |_| window.close());
    }
    {
        let (window, path, stack) = (window.clone(), path.to_path_buf(), stack.clone());
        save.connect_clicked(move |_| {
            let mut writes = Vec::new();
            for p in &pages {
                match (p.collect)() {
                    Ok(w) => writes.extend(w),
                    Err(e) => {
                        stack.set_visible_child_name(p.name);
                        error.set_text(&e);
                        error.set_visible(true);
                        return;
                    }
                }
            }
            if let Err(e) = write_all(&path, &writes) {
                error.set_text(&format!("Could not save: {e}"));
                error.set_visible(true);
                return;
            }
            for p in &pages {
                (p.saved)();
            }
            window.close();
        });
    }

    let keys = gtk::EventControllerKey::new();
    {
        let window = window.clone();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape {
                window.close();
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
    }
    window.add_controller(keys);
    window.present();
}

/// Writes table by table, in the order the pages gave them.
fn write_all(path: &Path, writes: &[Write]) -> Result<(), String> {
    let mut tables: Vec<&str> = Vec::new();
    for w in writes {
        if !tables.contains(&w.table) {
            tables.push(w.table);
        }
    }
    for table in tables {
        let pairs: Vec<(&str, String)> = writes
            .iter()
            .filter(|w| w.table == table)
            .map(|w| (w.key, w.value.clone()))
            .collect();
        config::set_keys(path, table, &pairs)?;
    }
    Ok(())
}

// ── Helpers shared by the pages ──────────────────────────────────────────

fn grid() -> gtk::Grid {
    let g = gtk::Grid::new();
    g.set_row_spacing(10);
    g.set_column_spacing(16);
    g
}

fn label(text: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.set_xalign(0.0);
    l
}

fn heading(text: &str) -> gtk::Label {
    let l = label(text);
    l.add_css_class("heading");
    l.set_margin_top(6);
    l
}

fn hint(text: &str) -> gtk::Label {
    let l = label(text);
    l.add_css_class("dim-label");
    l.set_wrap(true);
    l.set_max_width_chars(52);
    l
}

fn switch(active: bool) -> gtk::Switch {
    let s = gtk::Switch::new();
    s.set_active(active);
    s.set_halign(gtk::Align::Start);
    s.set_valign(gtk::Align::Center);
    s
}

/// A path shown with ~ for the home folder.
pub(crate) fn tilde(path: &Path) -> String {
    let home = config::home();
    match path.strip_prefix(&home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".into(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}

/// An entry with a "Choose…" button that opens a file or folder dialog.
fn path_row(window: &gtk::Window, value: &str, folder: bool) -> (gtk::Box, gtk::Entry) {
    let entry = gtk::Entry::new();
    entry.set_text(value);
    entry.set_hexpand(true);
    entry.set_width_chars(30);
    let choose = gtk::Button::with_label("Choose…");
    {
        let (window, entry) = (window.clone(), entry.clone());
        choose.connect_clicked(move |_| {
            let dialog = gtk::FileDialog::new();
            let start = config::expand_tilde(entry.text().trim());
            if start.is_absolute() {
                let file = gio::File::for_path(&start);
                if folder {
                    dialog.set_initial_folder(Some(&file));
                } else if start.is_file() {
                    dialog.set_initial_file(Some(&file));
                }
            }
            let entry = entry.clone();
            let done = move |res: Result<gio::File, glib::Error>| {
                if let Some(p) = res.ok().and_then(|f| f.path()) {
                    entry.set_text(&tilde(&p));
                }
            };
            if folder {
                dialog.select_folder(Some(&window), gio::Cancellable::NONE, done);
            } else {
                dialog.open(Some(&window), gio::Cancellable::NONE, done);
            }
        });
    }
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    row.append(&entry);
    row.append(&choose);
    (row, entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_paths_use_a_tilde() {
        let home = config::home();
        assert_eq!(tilde(&home.join("Pictures")), "~/Pictures");
        assert_eq!(tilde(&home), "~");
        assert_eq!(tilde(Path::new("/srv/shots")), "/srv/shots");
    }
}
