//! Overlay keys, written like `Return`, `P`, `F5`, `Ctrl+C`, or
//! `Ctrl+Shift+S`: up to three modifiers (Ctrl, Shift, Alt, Super), then a
//! letter, a digit, F1–F12, or one of the names in `NAMED`.

use gtk::gdk;

#[derive(Clone, Debug, PartialEq)]
pub struct Key {
    pub keyval: gdk::Key,
    pub mods: gdk::ModifierType,
    /// The key as shown on the toolbar, e.g. "Ctrl+C".
    pub text: String,
}

/// (written, XKB name, shown)
const NAMED: [(&str, &str, &str); 11] = [
    ("return", "Return", "Return"),
    ("enter", "KP_Enter", "Enter"),
    ("space", "space", "Space"),
    ("tab", "Tab", "Tab"),
    ("backspace", "BackSpace", "Backspace"),
    ("escape", "Escape", "Escape"),
    ("esc", "Escape", "Escape"),
    ("delete", "Delete", "Delete"),
    ("insert", "Insert", "Insert"),
    ("home", "Home", "Home"),
    ("end", "End", "End"),
];

fn mod_mask() -> gdk::ModifierType {
    gdk::ModifierType::CONTROL_MASK
        | gdk::ModifierType::SHIFT_MASK
        | gdk::ModifierType::ALT_MASK
        | gdk::ModifierType::SUPER_MASK
}

/// The key `spec` names, or None when it is not understood.
pub fn parse(spec: &str) -> Option<Key> {
    let parts: Vec<&str> = spec.split('+').map(str::trim).collect();
    if parts.len() > 4 || parts.iter().any(|p| p.is_empty()) {
        return None;
    }
    let (name, mod_names) = parts.split_last()?;
    let mut mods = gdk::ModifierType::empty();
    let mut text = Vec::new();
    for m in mod_names {
        let (bit, shown) = match m.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => (gdk::ModifierType::CONTROL_MASK, "Ctrl"),
            "shift" => (gdk::ModifierType::SHIFT_MASK, "Shift"),
            "alt" => (gdk::ModifierType::ALT_MASK, "Alt"),
            "super" | "meta" => (gdk::ModifierType::SUPER_MASK, "Super"),
            _ => return None,
        };
        if mods.contains(bit) {
            return None;
        }
        mods |= bit;
        text.push(shown.to_string());
    }
    let low = name.to_ascii_lowercase();
    let (xkb, shown) = if name.len() == 1 && name.chars().all(|c| c.is_ascii_alphanumeric()) {
        (low.clone(), name.to_ascii_uppercase())
    } else if let Some(n) = low
        .strip_prefix('f')
        .and_then(|n| n.parse::<u32>().ok())
        .filter(|n| (1..=12).contains(n))
    {
        (format!("F{n}"), format!("F{n}"))
    } else {
        let (_, xkb, shown) = NAMED.iter().find(|(k, _, _)| *k == low)?;
        (xkb.to_string(), shown.to_string())
    };
    let keyval = gdk::Key::from_name(&xkb)?;
    text.push(shown);
    Some(Key {
        keyval,
        mods,
        text: text.join("+"),
    })
}

fn is_enter(k: gdk::Key) -> bool {
    k == gdk::Key::Return || k == gdk::Key::KP_Enter || k == gdk::Key::ISO_Enter
}

/// Whether a key press is `key`. Return and the keypad Enter are one key.
pub fn matches(key: &Key, keyval: gdk::Key, state: gdk::ModifierType) -> bool {
    if state & mod_mask() != key.mods {
        return false;
    }
    let (got, want) = (keyval.to_lower(), key.keyval.to_lower());
    got == want || (is_enter(got) && is_enter(want))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specs_parse() {
        let k = parse("ctrl+shift+s").unwrap();
        assert_eq!(k.text, "Ctrl+Shift+S");
        assert_eq!(k.keyval, gdk::Key::s);
        assert_eq!(
            k.mods,
            gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK
        );
        assert_eq!(parse("Return").unwrap().keyval, gdk::Key::Return);
        assert_eq!(parse("esc").unwrap().text, "Escape");
        assert_eq!(parse("Space").unwrap().keyval, gdk::Key::space);
        assert_eq!(parse("enter").unwrap().keyval, gdk::Key::KP_Enter);
        assert_eq!(parse("Backspace").unwrap().text, "Backspace");
        assert_eq!(parse("F12").unwrap().keyval, gdk::Key::F12);
        assert_eq!(parse("7").unwrap().keyval, gdk::Key::_7);
        for bad in [
            "",
            "Ctrl+",
            "Hyper+C",
            "F13",
            "Ctrl+Ctrl+C",
            "a b",
            "Ctrl+C;x",
        ] {
            assert!(parse(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn presses_match() {
        let ctrl = gdk::ModifierType::CONTROL_MASK;
        let k = parse("Ctrl+C").unwrap();
        assert!(matches(&k, gdk::Key::c, ctrl));
        assert!(matches(&k, gdk::Key::C, ctrl));
        assert!(!matches(&k, gdk::Key::c, gdk::ModifierType::empty()));
        // Lock keys don't count as modifiers.
        assert!(matches(
            &k,
            gdk::Key::c,
            ctrl | gdk::ModifierType::LOCK_MASK
        ));
        let enter = parse("Return").unwrap();
        assert!(matches(
            &enter,
            gdk::Key::KP_Enter,
            gdk::ModifierType::empty()
        ));
    }
}
