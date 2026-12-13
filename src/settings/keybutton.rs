//! A button that shows a key and records a new one: click it, then press
//! the keys. Clicking elsewhere stops recording without a change.

use crate::capture::keys;
use gtk::{gdk, glib, prelude::*};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[derive(Clone)]
pub struct KeyButton {
    pub button: gtk::Button,
    value: Rc<RefCell<String>>,
}

/// The overlay's name for a key press, or None for a key it doesn't take.
pub fn spec_for(keyval: gdk::Key, state: gdk::ModifierType) -> Option<String> {
    let name = keyval.to_lower().name()?.to_string();
    let key = match name.as_str() {
        "Return" => "Return".to_string(),
        "KP_Enter" => "Enter".to_string(),
        "space" => "Space".to_string(),
        "Tab" | "ISO_Left_Tab" => "Tab".to_string(),
        "BackSpace" => "Backspace".to_string(),
        "Escape" | "Delete" | "Insert" | "Home" | "End" => name.clone(),
        n if n.len() == 1 && n.chars().all(|c| c.is_ascii_alphanumeric()) => n.to_ascii_uppercase(),
        n if n.starts_with('F') && n[1..].parse::<u32>().is_ok_and(|v| (1..=12).contains(&v)) => {
            n.to_string()
        }
        _ => return None,
    };
    let mut parts = Vec::new();
    if state.contains(gdk::ModifierType::CONTROL_MASK) {
        parts.push("Ctrl".to_string());
    }
    if state.contains(gdk::ModifierType::SHIFT_MASK) {
        parts.push("Shift".to_string());
    }
    if state.contains(gdk::ModifierType::ALT_MASK) {
        parts.push("Alt".to_string());
    }
    if state.contains(gdk::ModifierType::SUPER_MASK) {
        parts.push("Super".to_string());
    }
    parts.push(key);
    let spec = parts.join("+");
    keys::parse(&spec).map(|k| k.text)
}

fn is_modifier(keyval: gdk::Key) -> bool {
    keyval.name().is_some_and(|n| {
        [
            "Shift_L",
            "Shift_R",
            "Control_L",
            "Control_R",
            "Alt_L",
            "Alt_R",
            "Super_L",
            "Super_R",
            "Meta_L",
            "Meta_R",
            "ISO_Level3_Shift",
            "Caps_Lock",
            "Num_Lock",
        ]
        .contains(&n.as_str())
    })
}

impl KeyButton {
    pub fn new(initial: &str) -> KeyButton {
        let shown = keys::parse(initial)
            .map(|k| k.text)
            .unwrap_or_else(|| initial.to_string());
        let button = gtk::Button::with_label(&shown);
        button.set_halign(gtk::Align::Start);
        button.set_tooltip_text(Some("Click, then press the new key"));
        let value = Rc::new(RefCell::new(shown));
        let recording = Rc::new(Cell::new(false));

        {
            let (value, recording) = (value.clone(), recording.clone());
            button.connect_clicked(move |b| {
                if recording.get() {
                    recording.set(false);
                    b.set_label(&value.borrow());
                } else {
                    recording.set(true);
                    b.set_label("Press keys…");
                }
            });
        }

        let keys_ctl = gtk::EventControllerKey::new();
        {
            let (button, value, recording) = (button.clone(), value.clone(), recording.clone());
            keys_ctl.connect_key_pressed(move |_, keyval, _, state| {
                if !recording.get() {
                    return glib::Propagation::Proceed;
                }
                if is_modifier(keyval) {
                    return glib::Propagation::Stop;
                }
                recording.set(false);
                match spec_for(keyval, state) {
                    Some(spec) => *value.borrow_mut() = spec,
                    None => button.set_tooltip_text(Some(
                        "That key can't be used. Use a letter, digit, F1–F12, Return, Space, Tab, Backspace, Escape, Delete, Insert, Home, or End.",
                    )),
                }
                button.set_label(&value.borrow());
                glib::Propagation::Stop
            });
        }
        button.add_controller(keys_ctl);

        let focus = gtk::EventControllerFocus::new();
        {
            let (button, value, recording) = (button.clone(), value.clone(), recording.clone());
            focus.connect_leave(move |_| {
                if recording.replace(false) {
                    button.set_label(&value.borrow());
                }
            });
        }
        button.add_controller(focus);

        KeyButton { button, value }
    }

    pub fn value(&self) -> String {
        self.value.borrow().clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presses_become_specs() {
        let ctrl = gdk::ModifierType::CONTROL_MASK;
        let shift = gdk::ModifierType::SHIFT_MASK;
        assert_eq!(spec_for(gdk::Key::c, ctrl).as_deref(), Some("Ctrl+C"));
        assert_eq!(
            spec_for(gdk::Key::S, ctrl | shift).as_deref(),
            Some("Ctrl+Shift+S")
        );
        assert_eq!(
            spec_for(gdk::Key::Return, gdk::ModifierType::empty()).as_deref(),
            Some("Return")
        );
        assert_eq!(
            spec_for(gdk::Key::F5, gdk::ModifierType::empty()).as_deref(),
            Some("F5")
        );
        assert_eq!(
            spec_for(gdk::Key::space, gdk::ModifierType::empty()).as_deref(),
            Some("Space")
        );
        assert_eq!(spec_for(gdk::Key::Print, gdk::ModifierType::empty()), None);
    }
}
