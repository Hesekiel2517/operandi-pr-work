//! #88: how a menu entry shows its shortcut. On a Mac, the way Apple's
//! menu guidelines write it (⌃⌥⇧⌘ then the key, no "+", no brackets);
//! elsewhere the input map's own text ("Ctrl+Shift+S"). Menu titles carry
//! it after a tab ("Undo\t⌘Z"): the native menu right-aligns it in the
//! secondary label colour, the in-window menu as a button's shortcut text
//! (UIC-22: a shortcut sits at the entry's right end). The platform
//! choice and the input map's text live in `menu_chord_text`
//! (input_devices), so menus don't reach up into input.

/// The separator between an entry's label and its shortcut in a title.
pub(crate) const SEPARATOR: char = '\t';

/// `title`'s label and shortcut ("" when it has none).
pub(crate) fn split(title: &str) -> (&str, &str) {
    title.split_once(SEPARATOR).unwrap_or((title, ""))
}

/// Input-map binding `binding` as a Mac menu writes it ("" when empty).
pub(crate) fn mac_chord_text(binding: &str) -> String {
    let binding = binding.trim();
    if binding.is_empty() {
        return String::new();
    }
    let mut parts: Vec<&str> = binding.split('+').collect();
    // "Shift++" style bindings name the plus key itself.
    let key = if binding.ends_with("++") {
        parts.truncate(parts.len().saturating_sub(2));
        "+"
    } else {
        parts.pop().unwrap_or_default()
    };
    let has = |names: &[&str]| {
        parts
            .iter()
            .any(|p| names.iter().any(|n| p.eq_ignore_ascii_case(n)))
    };
    // Custom modifier keys (G13) come first, by name: "D+⇧W".
    const STANDARD: [&str; 8] = [
        "Ctrl", "Control", "Alt", "Option", "Opt", "Shift", "Cmd", "Command",
    ];
    let mut out: String = parts
        .iter()
        .filter(|p| !p.is_empty() && !STANDARD.iter().any(|n| p.eq_ignore_ascii_case(n)))
        .map(|p| format!("{p}+"))
        .collect();
    // Apple's order: Control, Option, Shift, Command.
    if has(&["Ctrl", "Control"]) {
        out.push('⌃');
    }
    if has(&["Alt", "Option", "Opt"]) {
        out.push('⌥');
    }
    if has(&["Shift"]) {
        out.push('⇧');
    }
    if has(&["Cmd", "Command"]) {
        out.push('⌘');
    }
    out.push_str(&mac_key(key));
    out
}

/// A key's name as a Mac menu writes it.
fn mac_key(key: &str) -> String {
    let named = match key.to_ascii_lowercase().as_str() {
        "tab" => "⇥",
        "enter" | "return" => "↩",
        "escape" | "esc" => "⎋",
        "backspace" => "⌫",
        "delete" => "⌦",
        "space" => "Space",
        "arrowup" | "up" => "↑",
        "arrowdown" | "down" => "↓",
        "arrowleft" | "left" => "←",
        "arrowright" | "right" => "→",
        "home" => "↖",
        "end" => "↘",
        "pageup" => "⇞",
        "pagedown" => "⇟",
        _ => "",
    };
    if !named.is_empty() {
        return named.to_owned();
    }
    if let Some(rest) = key.strip_prefix("Numpad") {
        return format!("Keypad {rest}");
    }
    if key.chars().count() == 1 {
        return key.to_uppercase();
    }
    key.to_owned()
}

/// A native key equivalent (`keyEquivalent` "s", "S" for Shift+Cmd+S)
/// as an input-map binding, or "" when it isn't one key.
pub(crate) fn key_equivalent_binding(key: &str) -> String {
    let mut chars = key.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else {
        return String::new();
    };
    let shift = c.is_uppercase();
    format!(
        "{}Cmd+{}",
        if shift { "Shift+" } else { "" },
        c.to_ascii_uppercase()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mac_shortcuts_read_as_apple_writes_them() {
        let mac = mac_chord_text;
        assert_eq!(mac("Cmd+Z"), "⌘Z");
        assert_eq!(mac("Shift+Cmd+Z"), "⇧⌘Z");
        assert_eq!(mac("Cmd+Shift+S"), "⇧⌘S");
        assert_eq!(mac("Alt+Shift+E"), "⌥⇧E");
        assert_eq!(mac("Ctrl+E"), "⌃E");
        assert_eq!(mac("Cmd+,"), "⌘,");
        assert_eq!(mac("W"), "W");
        assert_eq!(mac("Shift+Tab"), "⇧⇥");
        assert_eq!(mac("F6"), "F6");
        assert_eq!(mac("Numpad1"), "Keypad 1");
        assert_eq!(mac("Alt+Shift+Space"), "⌥⇧Space");
        assert_eq!(mac(""), "");
    }

    #[test]
    fn key_equivalents_read_as_bindings() {
        assert_eq!(key_equivalent_binding("s"), "Cmd+S");
        assert_eq!(key_equivalent_binding("S"), "Shift+Cmd+S");
        assert_eq!(key_equivalent_binding(""), "");
    }

    #[test]
    fn titles_split_at_the_tab() {
        assert_eq!(split("Undo\t⌘Z"), ("Undo", "⌘Z"));
        assert_eq!(split("Save"), ("Save", ""));
    }
}
