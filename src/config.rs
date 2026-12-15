//! `~/.config/tack/config.toml`, merged under the command-line flags into
//! the `Settings` the editor uses. Every key is optional:
//!
//! ```toml
//! [general]
//! output-filename = "~/Pictures/Screenshots/tack-%Y-%m-%d_%H-%M-%S.png"
//! copy-command = "wl-copy"
//! actions-on-enter = ["save-to-clipboard"]
//! actions-on-escape = ["exit"]
//! early-exit = ["copy"]
//! save-after-copy = false
//! initial-tool = "arrow"
//! annotation-size-factor = 1.0
//! corner-roundness = 12
//! font-family = "Inter"
//! default-fill-shapes = false
//! disable-notifications = false
//! default-color = "#ef4444"     # else the first palette color
//! default-size = 4              # 1 to 40
//! default-view = "actual"       # "actual" (1:1) or "fit"
//!
//! [colors]
//! palette = ["#ef4444", "#f97316", "#facc15", "#22c55e", "#3b82f6", "#a855f7", "#ffffff", "#000000"]
//!
//! [capture]                     # tack capture
//! folder = "~/Pictures/Screenshots"   # default: your Pictures folder
//! file-name = "screenshot-%Y-%m-%d_%H-%M-%S.png"
//! notify = true                 # the "Screenshot saved" toast
//! adjust = true                 # false: capture as soon as the drag ends
//!
//! [capture.keys]                # keys in the selection overlay
//! capture = "Return"            # does the command's action
//! copy = "Ctrl+C"
//! save = "Ctrl+S"
//! pin = "Ctrl+P"
//! edit = "Ctrl+E"
//! text = "Ctrl+O"              # OCR: read the text
//! cancel = "Escape"
//!
//! [ocr]                         # tack ocr, and OCR in tack capture
//! lang = "eng"                  # tesseract languages, e.g. "eng+deu"
//! copy = true
//! notify = true                 # a toast with the start of the text
//! command = "my-script"         # optional: gets the text on stdin
//! ```
//!
//! Capture keys missing from `[capture]` are read from the older
//! `~/.config/hypr/capture.conf` when it is there.

use crate::cli::{Action, Cli, EarlyExit};
use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Deserialize, Default, Debug)]
#[serde(rename_all = "kebab-case", default)]
struct General {
    output_filename: Option<String>,
    copy_command: Option<String>,
    actions_on_enter: Option<Vec<Action>>,
    actions_on_escape: Option<Vec<Action>>,
    actions_on_right_click: Option<Vec<Action>>,
    early_exit: Option<Vec<EarlyExit>>,
    save_after_copy: Option<bool>,
    auto_copy: Option<bool>,
    initial_tool: Option<String>,
    annotation_size_factor: Option<f64>,
    corner_roundness: Option<f64>,
    font_family: Option<String>,
    font_style: Option<String>,
    default_fill_shapes: Option<bool>,
    default_hide_toolbars: Option<bool>,
    disable_notifications: Option<bool>,
    zoom_factor: Option<f64>,
    pin_save_dir: Option<String>,
    default_color: Option<String>,
    default_size: Option<f64>,
    default_view: Option<StartView>,
}

/// How the editor first shows the image.
#[derive(Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum StartView {
    /// 1:1, centered.
    #[default]
    Actual,
    /// Scaled down to fit the window.
    Fit,
}

impl StartView {
    pub fn key(self) -> &'static str {
        match self {
            StartView::Actual => "actual",
            StartView::Fit => "fit",
        }
    }
}

pub const SIZE_MIN: f64 = 1.0;
pub const SIZE_MAX: f64 = 40.0;
pub const SIZE_DEFAULT: f64 = 4.0;

#[derive(Deserialize, Default, Debug)]
#[serde(default)]
struct Colors {
    palette: Option<Vec<String>>,
}

#[derive(Deserialize, Default, Debug)]
#[serde(rename_all = "kebab-case", default)]
struct CaptureFile {
    folder: Option<String>,
    file_name: Option<String>,
    notify: Option<bool>,
    adjust: Option<bool>,
    keys: CaptureKeysFile,
}

#[derive(Deserialize, Default, Debug)]
#[serde(default)]
struct CaptureKeysFile {
    capture: Option<String>,
    copy: Option<String>,
    save: Option<String>,
    pin: Option<String>,
    edit: Option<String>,
    text: Option<String>,
    cancel: Option<String>,
}

#[derive(Deserialize, Default, Debug)]
#[serde(default)]
struct OcrFile {
    lang: Option<String>,
    copy: Option<bool>,
    notify: Option<bool>,
    command: Option<String>,
}

/// `tack ocr` settings.
#[derive(Clone, Debug, PartialEq)]
pub struct Ocr {
    pub lang: String,
    pub copy: bool,
    pub notify: bool,
    /// A program name or path, no arguments.
    pub command: Option<String>,
}

/// tesseract languages: codes joined by +.
/// A capture file name template that, with its date codes filled in, is
/// one ordinary name in the folder: not empty, `.` or `..`, and no `/`
/// (`%D` gives "12/14/26").
pub fn file_name_ok(template: &str) -> bool {
    let t = template.trim();
    !t.is_empty() && !t.contains('/') && single_name(&crate::editor::actions::format_name(t))
}

/// One ordinary path component.
pub fn single_name(name: &str) -> bool {
    use std::path::Component;
    let mut parts = Path::new(name).components();
    !name.contains('/')
        && matches!(
            (parts.next(), parts.next()),
            (Some(Component::Normal(_)), None)
        )
}

pub const FILE_NAME_RULE: &str =
    "can't be empty, . or .., or have a / (%D and %x give one, so use %m-%d-%y)";

pub fn ocr_lang_ok(lang: &str) -> bool {
    !lang.is_empty()
        && lang
            .split('+')
            .all(|c| !c.is_empty() && c.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_'))
}

/// One program name or path, no arguments or shell characters.
pub fn program_ok(text: &str) -> bool {
    let mut chars = text.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphanumeric() || "._/~+".contains(c))
        && chars.all(|c| c.is_ascii_alphanumeric() || "._/~+-".contains(c))
}

#[derive(Deserialize, Default, Debug)]
#[serde(default)]
struct File {
    general: General,
    colors: Colors,
    capture: CaptureFile,
    ocr: OcrFile,
}

/// Keys in the capture overlay, as written (checked when the overlay opens).
#[derive(Clone, Debug, PartialEq)]
pub struct CaptureKeys {
    pub capture: String,
    pub copy: String,
    pub save: String,
    pub pin: String,
    pub edit: String,
    pub text: String,
    pub cancel: String,
}

impl Default for CaptureKeys {
    fn default() -> Self {
        CaptureKeys {
            capture: "Return".into(),
            copy: "Ctrl+C".into(),
            save: "Ctrl+S".into(),
            pin: "Ctrl+P".into(),
            edit: "Ctrl+E".into(),
            text: "Ctrl+O".into(),
            cancel: "Escape".into(),
        }
    }
}

/// `tack capture` settings.
#[derive(Clone, Debug)]
pub struct Capture {
    pub folder: PathBuf,
    /// strftime codes work; a name with a / is refused.
    pub file_name: String,
    pub notify: bool,
    pub adjust: bool,
    pub keys: CaptureKeys,
}

pub const CAPTURE_FILE_NAME: &str = "screenshot-%Y-%m-%d_%H-%M-%S.png";

/// Everything the editor needs, flags over config over defaults.
#[derive(Clone, Debug)]
pub struct Settings {
    pub output_filename: Option<String>,
    pub copy_command: Option<String>,
    pub actions_on_enter: Vec<Action>,
    pub actions_on_escape: Vec<Action>,
    pub actions_on_right_click: Vec<Action>,
    pub early_exit: Vec<EarlyExit>,
    pub save_after_copy: bool,
    pub auto_copy: bool,
    pub initial_tool: Option<String>,
    pub size_factor: f64,
    pub corner_roundness: f64,
    pub font_family: String,
    pub font_style: String,
    pub fill_shapes: bool,
    pub hide_toolbars: bool,
    pub notifications: bool,
    pub zoom_factor: f64,
    pub palette: Vec<String>,
    /// Starting color: `default-color`, else the first palette color.
    pub color: String,
    pub size: f64,
    pub view: StartView,
    /// The config file these came from; the settings window writes here.
    pub config_path: PathBuf,
    pub fullscreen: bool,
    pub resize: Option<(i32, i32)>,
    pub title: String,
    pub decorated: bool,
}

pub const DEFAULT_PALETTE: [&str; 8] = [
    "#ef4444", "#f97316", "#facc15", "#22c55e", "#3b82f6", "#a855f7", "#ffffff", "#000000",
];

pub fn config_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home().join(".config"))
        .join("tack")
}

pub fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

/// `~/x` → `$HOME/x`. Other paths are returned as they are.
pub fn expand_tilde(path: &str) -> PathBuf {
    if path == "~" {
        home()
    } else if let Some(rest) = path.strip_prefix("~/") {
        home().join(rest)
    } else {
        PathBuf::from(path)
    }
}

/// Whether the config file reads (a missing file does).
pub fn check(path: &Path) -> Result<(), String> {
    read_file(path).map(|_| ())
}

fn read_file(path: &Path) -> Result<File, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(File::default()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

fn parse_size(text: &str) -> Option<(i32, i32)> {
    let (w, h) = text.split_once(['x', 'X'])?;
    let w = w.trim().parse::<i32>().ok()?;
    let h = h.trim().parse::<i32>().ok()?;
    (w > 0 && h > 0).then_some((w, h))
}

pub fn color_ok(text: &str) -> bool {
    let hex = text.strip_prefix('#').unwrap_or("");
    matches!(hex.len(), 6 | 8) && hex.chars().all(|c| c.is_ascii_hexdigit())
}

impl Settings {
    /// Flags over the config file over defaults. A broken config file is
    /// reported and ignored, so the editor still opens.
    pub fn load(cli: &Cli) -> Settings {
        let path = cli
            .config
            .clone()
            .unwrap_or_else(|| config_dir().join("config.toml"));
        let file = read_file(&path).unwrap_or_else(|e| {
            eprintln!("tack: ignoring config: {e}");
            File::default()
        });
        let g = file.general;

        let enter = cli
            .actions_on_enter
            .clone()
            .or_else(|| cli.action_on_enter.map(|a| vec![a]))
            .or(g.actions_on_enter)
            .unwrap_or_else(|| vec![Action::SaveToClipboard]);

        let palette: Vec<String> = file
            .colors
            .palette
            .unwrap_or_default()
            .into_iter()
            .filter(|c| color_ok(c))
            .collect();
        let palette = if palette.is_empty() {
            DEFAULT_PALETTE.iter().map(|s| s.to_string()).collect()
        } else {
            palette
        };
        let color = g
            .default_color
            .filter(|c| color_ok(c))
            .unwrap_or_else(|| palette[0].clone());

        Settings {
            output_filename: cli.output_filename.clone().or(g.output_filename),
            copy_command: cli.copy_command.clone().or(g.copy_command),
            actions_on_enter: enter,
            actions_on_escape: cli
                .actions_on_escape
                .clone()
                .or(g.actions_on_escape)
                .unwrap_or_else(|| vec![Action::Exit]),
            actions_on_right_click: cli
                .actions_on_right_click
                .clone()
                .or(g.actions_on_right_click)
                .unwrap_or_default(),
            early_exit: cli.early_exit.clone().or(g.early_exit).unwrap_or_default(),
            save_after_copy: cli.save_after_copy || g.save_after_copy.unwrap_or(false),
            auto_copy: cli.auto_copy || g.auto_copy.unwrap_or(false),
            initial_tool: cli.initial_tool.clone().or(g.initial_tool),
            size_factor: cli
                .annotation_size_factor
                .or(g.annotation_size_factor)
                .filter(|f| *f > 0.0 && *f <= 10.0)
                .unwrap_or(1.0),
            corner_roundness: cli
                .corner_roundness
                .or(g.corner_roundness)
                .unwrap_or(12.0)
                .clamp(0.0, 200.0),
            font_family: cli
                .font_family
                .clone()
                .or(g.font_family)
                .unwrap_or_else(|| "Sans".into()),
            font_style: cli.font_style.clone().or(g.font_style).unwrap_or_default(),
            fill_shapes: cli.default_fill_shapes || g.default_fill_shapes.unwrap_or(false),
            hide_toolbars: cli.default_hide_toolbars || g.default_hide_toolbars.unwrap_or(false),
            notifications: !(cli.disable_notifications || g.disable_notifications.unwrap_or(false)),
            zoom_factor: cli
                .zoom_factor
                .or(g.zoom_factor)
                .filter(|f| *f > 1.0 && *f < 4.0)
                .unwrap_or(1.1),
            palette,
            color,
            size: g
                .default_size
                .filter(|s| s.is_finite())
                .map(|s| s.clamp(SIZE_MIN, SIZE_MAX).round())
                .unwrap_or(SIZE_DEFAULT),
            view: g.default_view.unwrap_or_default(),
            config_path: path,
            fullscreen: cli.fullscreen.is_some(),
            resize: cli.resize.as_deref().and_then(parse_size),
            title: cli.title.clone().unwrap_or_else(|| "Tack".into()),
            decorated: !cli.no_window_decoration,
        }
    }
}

/// A value as TOML writes it: strings quoted and escaped.
pub fn toml_string(s: &str) -> String {
    toml::Value::String(s.to_string()).to_string()
}

/// Sets `key = value` lines in one table of the config file (values
/// already in TOML form), keeping every other line, and writes it
/// atomically. The result must parse, or nothing is written.
pub fn set_keys(path: &Path, table: &str, pairs: &[(&str, String)]) -> Result<(), String> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let text = set_table_keys(&text, table, pairs);
    toml::from_str::<File>(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    crate::image_io::write_atomic(path, text.as_bytes())
}

/// Sets `key = value` lines in `[table]`: replaces a key that is there,
/// adds one that isn't, and adds the table if the file has none
/// (`[general]` first, any other at the end).
fn set_table_keys(text: &str, table: &str, pairs: &[(&str, String)]) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let header = |l: &str| l.trim_start().starts_with('[');
    let title = format!("[{table}]");
    let start = match lines.iter().position(|l| l.trim() == title) {
        Some(i) => i,
        None if table == "general" => {
            // A new [general] goes first, so keys above any other table stay put.
            let at = lines.iter().position(|l| header(l)).unwrap_or(lines.len());
            lines.insert(at, title);
            if at < lines.len() - 1 {
                lines.insert(at + 1, String::new());
            }
            at
        }
        None => {
            while lines.last().is_some_and(|l| l.trim().is_empty()) {
                lines.pop();
            }
            if !lines.is_empty() {
                lines.push(String::new());
            }
            lines.push(title);
            lines.len() - 1
        }
    };
    for (key, value) in pairs {
        let end = lines[start + 1..]
            .iter()
            .position(|l| header(l))
            .map_or(lines.len(), |i| start + 1 + i);
        let line = format!("{key} = {value}");
        let found = (start + 1..end).find(|&i| {
            lines[i]
                .split_once('=')
                .is_some_and(|(k, _)| k.trim() == *key)
        });
        match found {
            Some(i) => lines[i] = line,
            None => {
                // After the table's last key, before trailing blank lines.
                let mut at = end;
                while at > start + 1 && lines[at - 1].trim().is_empty() {
                    at -= 1;
                }
                lines.insert(at, line);
            }
        }
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// The XDG Pictures folder, else ~/Pictures.
pub fn pictures_dir() -> PathBuf {
    gtk::glib::user_special_dir(gtk::glib::UserDirectory::Pictures)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home().join("Pictures"))
}

/// key=value lines of the older capture.conf. Never run, only read.
fn read_legacy_capture() -> Vec<(String, String)> {
    let path = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home().join(".config"))
        .join("hypr/capture.conf");
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect()
}

/// `[capture]` over capture.conf over defaults.
pub fn capture(path: &Path) -> Capture {
    let file = read_file(path).unwrap_or_else(|e| {
        eprintln!("tack: ignoring config: {e}");
        File::default()
    });
    capture_from(file.capture, &read_legacy_capture())
}

fn capture_from(c: CaptureFile, legacy: &[(String, String)]) -> Capture {
    let old = |key: &str| {
        legacy
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
            .filter(|v| !v.is_empty())
    };
    let flag = |key: &str| old(key).map(|v| v != "0");
    let d = CaptureKeys::default();
    let k = c.keys;
    let pick = |new: Option<String>, old_key: &str, def: String| {
        new.or_else(|| old(old_key)).unwrap_or(def)
    };
    Capture {
        folder: c
            .folder
            .or_else(|| old("screenshot_dir"))
            .map(|p| expand_tilde(&p))
            .filter(|p| p.is_absolute())
            .unwrap_or_else(pictures_dir),
        file_name: c
            .file_name
            .map(|n| n.trim().to_string())
            .filter(|n| file_name_ok(n))
            .unwrap_or_else(|| CAPTURE_FILE_NAME.into()),
        notify: c.notify.or(flag("screenshot_notify")).unwrap_or(true),
        adjust: c.adjust.or(flag("screenshot_adjust")).unwrap_or(true),
        keys: CaptureKeys {
            capture: pick(k.capture, "screenshot_key_default", d.capture),
            copy: pick(k.copy, "screenshot_key_copy", d.copy),
            save: pick(k.save, "screenshot_key_save", d.save),
            pin: pick(k.pin, "screenshot_key_pin", d.pin),
            edit: k.edit.unwrap_or(d.edit),
            text: k.text.unwrap_or(d.text),
            cancel: pick(k.cancel, "screenshot_key_cancel", d.cancel),
        },
    }
}

/// `[ocr]` over capture.conf over defaults.
pub fn ocr(path: &Path) -> Ocr {
    let file = read_file(path).unwrap_or_default();
    ocr_from(file.ocr, &read_legacy_capture())
}

fn ocr_from(o: OcrFile, legacy: &[(String, String)]) -> Ocr {
    let old = |key: &str| {
        legacy
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
    };
    let flag = |key: &str| old(key).filter(|v| !v.is_empty()).map(|v| v != "0");
    let lang = o
        .lang
        .or_else(|| old("ocr_lang"))
        .filter(|l| ocr_lang_ok(l))
        .unwrap_or_else(|| "eng".into());
    let command = o
        .command
        .or_else(|| old("ocr_command"))
        .map(|c| c.trim().to_string())
        .filter(|c| program_ok(c))
        .map(|c| expand_tilde(&c).to_string_lossy().into_owned());
    Ocr {
        lang,
        copy: o.copy.or(flag("ocr_copy")).unwrap_or(true),
        notify: o.notify.or(flag("ocr_notify")).unwrap_or(true),
        command,
    }
}

/// The configured copy command, for the pins' Copy (read when used, so a
/// change applies to pins already open).
pub fn copy_command() -> Option<String> {
    read_file(&config_dir().join("config.toml"))
        .ok()?
        .general
        .copy_command
        .filter(|c| !c.trim().is_empty())
}

/// Folder the pin menu's Save writes to.
pub fn pin_save_dir() -> PathBuf {
    let file = read_file(&config_dir().join("config.toml")).unwrap_or_default();
    file.general
        .pin_save_dir
        .map(|p| expand_tilde(&p))
        .unwrap_or_else(|| home().join("Pictures"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_colors() {
        assert_eq!(parse_size("800x600"), Some((800, 600)));
        assert_eq!(parse_size("smart"), None);
        assert!(color_ok("#a855f7"));
        assert!(!color_ok("purple"));
    }

    #[test]
    fn config_keys_parse() {
        let f: File = toml::from_str(
            "[general]\nactions-on-enter = [\"save-to-clipboard\", \"exit\"]\nsave-after-copy = true\n[colors]\npalette = [\"#ff0000\"]\n",
        )
        .unwrap();
        assert_eq!(f.general.actions_on_enter.unwrap().len(), 2);
        assert_eq!(f.colors.palette.unwrap(), vec!["#ff0000".to_string()]);
    }

    #[test]
    fn default_keys_parse() {
        let f: File = toml::from_str(
            "[general]\ndefault-color = \"#00ff00\"\ndefault-size = 9\ndefault-view = \"fit\"\n",
        )
        .unwrap();
        assert_eq!(f.general.default_view, Some(StartView::Fit));
        assert_eq!(f.general.default_size, Some(9.0));
    }

    #[test]
    fn capture_reads_its_table_then_capture_conf() {
        let f: File = toml::from_str(
            "[capture]\nfolder = \"/shots\"\nadjust = false\n[capture.keys]\ncopy = \"C\"\n",
        )
        .unwrap();
        let legacy = vec![
            ("screenshot_dir".to_string(), "/old".to_string()),
            ("screenshot_notify".to_string(), "0".to_string()),
            ("screenshot_key_copy".to_string(), "Ctrl+X".to_string()),
            ("screenshot_key_pin".to_string(), "P".to_string()),
        ];
        let c = capture_from(f.capture, &legacy);
        assert_eq!(c.folder, PathBuf::from("/shots"));
        assert!(!c.adjust);
        assert!(!c.notify);
        assert_eq!(c.keys.copy, "C");
        assert_eq!(c.keys.pin, "P");
        assert_eq!(c.keys.save, "Ctrl+S");
        assert_eq!(c.file_name, CAPTURE_FILE_NAME);

        let c = capture_from(CaptureFile::default(), &[]);
        assert!(c.adjust && c.notify);
        assert_eq!(c.keys, CaptureKeys::default());
    }

    #[test]
    fn file_names_stay_in_the_folder() {
        for good in [
            CAPTURE_FILE_NAME,
            "shot.png",
            "a..b.png",
            ".hidden.png",
            "%Y %H.png",
        ] {
            assert!(file_name_ok(good), "{good}");
        }
        for bad in [
            "", "  ", ".", "..", "a/b.png", "%D.png", "%x.png", "/abs.png",
        ] {
            assert!(!file_name_ok(bad), "{bad}");
        }
    }

    #[test]
    fn ocr_reads_its_table_then_capture_conf() {
        let f: File = toml::from_str("[ocr]\nlang = \"eng+deu\"\ncopy = false\n").unwrap();
        let legacy = vec![
            ("ocr_lang".to_string(), "fra".to_string()),
            ("ocr_notify".to_string(), "0".to_string()),
            ("ocr_command".to_string(), "~/bin/notes".to_string()),
        ];
        let o = ocr_from(f.ocr, &legacy);
        assert_eq!(o.lang, "eng+deu");
        assert!(!o.copy && !o.notify);
        assert_eq!(
            o.command,
            Some(home().join("bin/notes").to_string_lossy().into_owned())
        );

        let f: File = toml::from_str("[ocr]\nlang = \"eng;rm\"\ncommand = \"rm -rf /\"\n").unwrap();
        let o = ocr_from(f.ocr, &[]);
        assert_eq!(o.lang, "eng");
        assert_eq!(o.command, None);
        assert!(o.copy && o.notify);
    }

    #[test]
    fn other_tables_are_added_at_the_end() {
        let text = "[general]\ndefault-size = 2\n\n";
        let out = set_table_keys(text, "capture.keys", &[("copy", toml_string("Ctrl+C"))]);
        assert_eq!(
            out,
            "[general]\ndefault-size = 2\n\n[capture.keys]\ncopy = \"Ctrl+C\"\n"
        );
        let out = set_table_keys(&out, "capture.keys", &[("copy", toml_string("C"))]);
        assert!(out.ends_with("[capture.keys]\ncopy = \"C\"\n"));
        let v: toml::Value = toml::from_str(&format!("k = {}", toml_string("a\"b'c"))).unwrap();
        assert_eq!(v["k"].as_str(), Some("a\"b'c"));
    }

    #[test]
    fn general_keys_are_set_in_place() {
        let pairs = [("default-size", "7".to_string())];
        // Empty file: the table is made.
        assert_eq!(
            set_table_keys("", "general", &pairs),
            "[general]\ndefault-size = 7\n"
        );
        // A key that is there is replaced; comments and other tables stay.
        let text = "# mine\n[general]\ndefault-size = 2 # old\ncopy-command = \"wl-copy\"\n\n[colors]\npalette = []\n";
        assert_eq!(
            set_table_keys(text, "general", &pairs),
            "# mine\n[general]\ndefault-size = 7\ncopy-command = \"wl-copy\"\n\n[colors]\npalette = []\n"
        );
        // A missing key goes at the end of [general], not into [colors].
        let text = "[general]\ncopy-command = \"wl-copy\"\n\n[colors]\npalette = []\n";
        assert_eq!(
            set_table_keys(text, "general", &pairs),
            "[general]\ncopy-command = \"wl-copy\"\ndefault-size = 7\n\n[colors]\npalette = []\n"
        );
        // No [general] yet: it goes before the first table.
        let text = "[colors]\npalette = []\n";
        assert_eq!(
            set_table_keys(text, "general", &pairs),
            "[general]\ndefault-size = 7\n\n[colors]\npalette = []\n"
        );
    }
}
