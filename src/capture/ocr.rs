//! Reading text from a captured region with tesseract, then copying it,
//! handing it to a program on stdin, and showing the start of it in a toast.

use crate::clipboard::{self, find_program};
use crate::config::Ocr;
use crate::notify;
use std::io::Write;
use std::process::{Command, Stdio};

pub fn available() -> bool {
    find_program("tesseract").is_some()
}

/// The text in a PNG image, trimmed. `lang` is like "eng" or "eng+deu".
pub fn read(png: &[u8], lang: &str) -> Result<String, String> {
    let tesseract = find_program("tesseract").ok_or(
        "tesseract is not installed (Arch: tesseract tesseract-data-eng; Ubuntu: tesseract-ocr)",
    )?;
    let mut child = Command::new(tesseract)
        .args(["stdin", "stdout", "-l", lang])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("tesseract: {e}"))?;
    // Write from a thread: a big image could fill the pipe while tesseract
    // is still waiting to be read from.
    let mut stdin = child.stdin.take().ok_or("tesseract: no stdin")?;
    let data = png.to_vec();
    let writer = std::thread::spawn(move || stdin.write_all(&data));
    let out = child
        .wait_with_output()
        .map_err(|e| format!("tesseract: {e}"))?;
    let _ = writer.join();
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr);
        let line = why
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("failed");
        return Err(format!("tesseract: {}", line.trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Copies, runs the program, and shows the toast, as the settings say.
pub fn deliver(text: &str, cfg: &Ocr, copy_command: Option<&str>) -> Result<(), String> {
    if text.trim().is_empty() {
        if cfg.notify {
            notify::send_as("OCR", "OCR", "No text found");
        }
        return Ok(());
    }
    if cfg.copy {
        clipboard::copy_text(text, copy_command)?;
    }
    if let Some(program) = &cfg.command
        && let Err(e) = hand_to(program, text)
    {
        notify::send_as("OCR", "OCR", &e);
    }
    if cfg.notify {
        let summary = if cfg.copy { "OCR copied" } else { "OCR done" };
        notify::send_as("OCR", summary, &preview(text, 100));
    }
    Ok(())
}

/// The program gets the text on stdin and keeps running after tack exits.
fn hand_to(program: &str, text: &str) -> Result<(), String> {
    let path = find_program(program).ok_or_else(|| format!("Program not found: {program}"))?;
    let mut child = Command::new(path)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{program}: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(text.as_bytes())
            .map_err(|e| format!("{program}: {e}"))?;
    }
    Ok(())
}

/// The first `max` characters, with … when cut.
fn preview(text: &str, max: usize) -> String {
    let mut out: String = text.chars().take(max).collect();
    if text.chars().count() > max {
        out.push('…');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn previews_cut_on_characters() {
        assert_eq!(preview("héllo", 2), "hé…");
        assert_eq!(preview("hi", 5), "hi");
    }

    #[test]
    fn a_missing_program_is_reported() {
        assert!(hand_to("surely-not-a-program-tack", "x").is_err());
    }
}
