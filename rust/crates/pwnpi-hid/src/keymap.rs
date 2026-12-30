use anyhow::Result;
use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

/// USB HID modifier bitmasks
pub const MOD_LCTRL: u8 = 0x01;
pub const MOD_LSHIFT: u8 = 0x02;
pub const MOD_LALT: u8 = 0x04;
pub const MOD_LGUI: u8 = 0x08;
pub const MOD_RCTRL: u8 = 0x10;
pub const MOD_RSHIFT: u8 = 0x20;
pub const MOD_RALT: u8 = 0x40;
pub const MOD_RGUI: u8 = 0x80;

#[derive(Debug, Deserialize)]
struct KeymapJson {
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "Mapping")]
    mapping: HashMap<String, Vec<StrokeJson>>,
}

#[derive(Debug, Deserialize)]
struct StrokeJson {
    #[serde(rename = "Modifiers", default)]
    modifiers: Vec<String>,
    #[serde(rename = "Keys", default)]
    keys: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Keymap {
    pub name: String,
    /// Maps a character to a sequence of (modifier_mask, hid_keycode) strokes.
    chars: HashMap<char, Vec<(u8, u8)>>,
}

impl Keymap {
    /// Built-in US QWERTY fallback so HID typing works even without JSON files.
    pub fn builtin_us() -> Self {
        let mut chars: HashMap<char, Vec<(u8, u8)>> = HashMap::new();
        for (i, c) in ('a'..='z').enumerate() {
            let code = 0x04 + i as u8;
            chars.insert(c, vec![(0, code)]);
            chars.insert(c.to_ascii_uppercase(), vec![(MOD_LSHIFT, code)]);
        }
        let digits = [
            ('1', '!', 0x1e),
            ('2', '@', 0x1f),
            ('3', '#', 0x20),
            ('4', '$', 0x21),
            ('5', '%', 0x22),
            ('6', '^', 0x23),
            ('7', '&', 0x24),
            ('8', '*', 0x25),
            ('9', '(', 0x26),
            ('0', ')', 0x27),
        ];
        for (lo, hi, code) in digits {
            chars.insert(lo, vec![(0, code)]);
            chars.insert(hi, vec![(MOD_LSHIFT, code)]);
        }
        let symbols = [
            ('\n', 0, 0x28),
            ('\t', 0, 0x2b),
            (' ', 0, 0x2c),
            ('-', 0, 0x2d),
            ('_', MOD_LSHIFT, 0x2d),
            ('=', 0, 0x2e),
            ('+', MOD_LSHIFT, 0x2e),
            ('[', 0, 0x2f),
            ('{', MOD_LSHIFT, 0x2f),
            (']', 0, 0x30),
            ('}', MOD_LSHIFT, 0x30),
            ('\\', 0, 0x31),
            ('|', MOD_LSHIFT, 0x31),
            (';', 0, 0x33),
            (':', MOD_LSHIFT, 0x33),
            ('\'', 0, 0x34),
            ('"', MOD_LSHIFT, 0x34),
            ('`', 0, 0x35),
            ('~', MOD_LSHIFT, 0x35),
            (',', 0, 0x36),
            ('<', MOD_LSHIFT, 0x36),
            ('.', 0, 0x37),
            ('>', MOD_LSHIFT, 0x37),
            ('/', 0, 0x38),
            ('?', MOD_LSHIFT, 0x38),
        ];
        for (c, m, code) in symbols {
            chars.insert(c, vec![(m, code)]);
        }
        Self {
            name: "us".into(),
            chars,
        }
    }

    /// Load a keymap by its JSON `"Name"` (case-insensitive, e.g. `"de"` loads `DE_ASCII.json`).
    pub fn load(keymaps_dir: &Path, layout: &str) -> Result<Self> {
        let wanted = layout.trim().to_lowercase();
        if wanted.is_empty() {
            return Ok(Self::builtin_us());
        }

        if let Ok(entries) = fs::read_dir(keymaps_dir) {
            for e in entries.flatten() {
                let p = e.path();
                if p.extension().and_then(|s| s.to_str()) != Some("json") {
                    continue;
                }
                let Ok(raw) = fs::read_to_string(&p) else {
                    continue;
                };
                let Ok(parsed) = serde_json::from_str::<KeymapJson>(&raw) else {
                    continue;
                };
                let name_lc = parsed.name.trim().to_lowercase();
                let stem_lc = p
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                if name_lc == wanted || stem_lc == wanted {
                    return Ok(Self::from_json(parsed));
                }
            }
        }

        Ok(Self::builtin_us())
    }

    fn from_json(parsed: KeymapJson) -> Self {
        let mut km = Self::builtin_us();
        km.name = parsed.name.trim().to_lowercase();
        for (ch_str, strokes) in parsed.mapping {
            let mut it = ch_str.chars();
            let Some(ch) = it.next() else { continue };
            if it.next().is_some() {
                continue;
            }
            let mut seq = Vec::new();
            for st in strokes {
                let mut mods = 0u8;
                for m in &st.modifiers {
                    mods |= parse_modifier_name(m);
                }
                let key = st
                    .keys
                    .first()
                    .and_then(|k| hid_key_code(k))
                    .unwrap_or(0);
                if mods != 0 || key != 0 {
                    seq.push((mods, key));
                }
            }
            if !seq.is_empty() {
                km.chars.insert(ch, seq);
            }
        }
        km
    }

    pub fn lookup_char(&self, ch: char) -> Option<&[(u8, u8)]> {
        self.chars.get(&ch).map(|v| v.as_slice())
    }
}

/// List available layout names by reading each JSON file's `"Name"` field (excluding `COMMON`).
pub fn list_layouts(keymaps_dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir(keymaps_dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            if let Ok(raw) = fs::read_to_string(&p) {
                if let Ok(parsed) = serde_json::from_str::<KeymapJson>(&raw) {
                    let name = parsed.name.trim().to_lowercase();
                    if !name.is_empty() && name != "common" && !out.contains(&name) {
                        out.push(name);
                    }
                }
            }
        }
    }
    if !out.contains(&"us".to_string()) {
        out.push("us".to_string());
    }
    out.sort();
    out
}

fn parse_modifier_name(name: &str) -> u8 {
    match name.trim().to_uppercase().as_str() {
        "MOD_LEFT_CONTROL" | "MOD_LCTRL" | "CTRL" | "CONTROL" | "LCTRL" => MOD_LCTRL,
        "MOD_LEFT_SHIFT" | "MOD_LSHIFT" | "SHIFT" | "LSHIFT" => MOD_LSHIFT,
        "MOD_LEFT_ALT" | "MOD_LALT" | "ALT" | "LALT" => MOD_LALT,
        "MOD_LEFT_GUI" | "MOD_LGUI" | "GUI" | "WINDOWS" | "WIN" | "SUPER" | "COMMAND" | "LGUI" => {
            MOD_LGUI
        }
        "MOD_RIGHT_CONTROL" | "MOD_RCTRL" | "RCTRL" => MOD_RCTRL,
        "MOD_RIGHT_SHIFT" | "MOD_RSHIFT" | "RSHIFT" => MOD_RSHIFT,
        "MOD_RIGHT_ALT" | "MOD_RALT" | "RALT" | "ALTGR" => MOD_RALT,
        "MOD_RIGHT_GUI" | "MOD_RGUI" | "RGUI" => MOD_RGUI,
        _ => 0,
    }
}

/// Map USB HID / Linux `KEY_*` or DuckyScript key names to USB HID usage IDs.
pub fn hid_key_code(name: &str) -> Option<u8> {
    let up = name.trim().to_uppercase();
    let s = up.strip_prefix("KEY_").unwrap_or(&up);

    if s.len() == 1 {
        let b = s.as_bytes()[0];
        if b.is_ascii_uppercase() {
            return Some(0x04 + (b - b'A'));
        }
        if (b'1'..=b'9').contains(&b) {
            return Some(0x1e + (b - b'1'));
        }
        if b == b'0' {
            return Some(0x27);
        }
    }

    match s {
        "ENTER" | "RETURN" => Some(0x28),
        "ESC" | "ESCAPE" => Some(0x29),
        "BACKSPACE" | "BKSP" => Some(0x2a),
        "TAB" => Some(0x2b),
        "SPACE" => Some(0x2c),
        "MINUS" => Some(0x2d),
        "EQUAL" => Some(0x2e),
        "LEFTBRACE" => Some(0x2f),
        "RIGHTBRACE" => Some(0x30),
        "BACKSLASH" | "HASHTILDE" => Some(0x31),
        "SEMICOLON" => Some(0x33),
        "APOSTROPHE" => Some(0x34),
        "GRAVE" => Some(0x35),
        "COMMA" => Some(0x36),
        "DOT" => Some(0x37),
        "SLASH" => Some(0x38),
        "CAPSLOCK" => Some(0x39),
        "F1" => Some(0x3a),
        "F2" => Some(0x3b),
        "F3" => Some(0x3c),
        "F4" => Some(0x3d),
        "F5" => Some(0x3e),
        "F6" => Some(0x3f),
        "F7" => Some(0x40),
        "F8" => Some(0x41),
        "F9" => Some(0x42),
        "F10" => Some(0x43),
        "F11" => Some(0x44),
        "F12" => Some(0x45),
        "PRINTSCREEN" | "SYSRQ" | "PRINT" | "PRINTSCR" => Some(0x46),
        "SCROLLLOCK" | "SCROLL" => Some(0x47),
        "PAUSE" | "BREAK" | "BRK" => Some(0x48),
        "INSERT" => Some(0x49),
        "HOME" => Some(0x4a),
        "PAGEUP" => Some(0x4b),
        "DELETE" | "DEL" => Some(0x4c),
        "END" => Some(0x4d),
        "PAGEDOWN" => Some(0x4e),
        "RIGHT" | "RIGHTARROW" => Some(0x4f),
        "LEFT" | "LEFTARROW" => Some(0x50),
        "DOWN" | "DOWNARROW" => Some(0x51),
        "UP" | "UPARROW" => Some(0x52),
        "NUMLOCK" => Some(0x53),
        "KPSLASH" => Some(0x54),
        "KPASTERISK" => Some(0x55),
        "KPMINUS" => Some(0x56),
        "KPPLUS" => Some(0x57),
        "KPENTER" => Some(0x58),
        "102ND" => Some(0x64),
        "MENU" | "APP" | "COMPOSE" => Some(0x65),
        _ => None,
    }
}

pub fn parse_key_combo(combo: &str, km: &Keymap) -> Option<(u8, u8)> {
    let mut mods = 0u8;
    let mut key = 0u8;
    for part in combo.split(|c| c == '+' || c == '-' || c == ' ') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        let m = parse_modifier_name(p);
        if m != 0 {
            mods |= m;
            continue;
        }
        if p.len() == 1 {
            let ch = p.chars().next().unwrap().to_ascii_lowercase();
            if let Some(strokes) = km.lookup_char(ch) {
                if let Some(&(cm, ck)) = strokes.first() {
                    mods |= cm;
                    key = ck;
                    continue;
                }
            }
        }
        if let Some(c) = hid_key_code(p) {
            key = c;
        }
    }
    if mods == 0 && key == 0 {
        None
    } else {
        Some((mods, key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn loads_german_keymap_correctly() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../keymaps");
        if !dir.exists() {
            return;
        }
        let layouts = list_layouts(&dir);
        assert!(layouts.contains(&"de".to_string()));
        assert!(layouts.contains(&"us".to_string()));
        assert!(!layouts.contains(&"common".to_string()));

        let de = Keymap::load(&dir, "de").unwrap();
        assert_eq!(de.name, "de");
        // German QWERTZ swaps Y and Z!
        assert_eq!(de.lookup_char('y'), Some(&[(0, 0x1d)][..])); // KEY_Z
        assert_eq!(de.lookup_char('z'), Some(&[(0, 0x1c)][..])); // KEY_Y
        // German '@' is Right-Alt + Q
        assert_eq!(de.lookup_char('@'), Some(&[(MOD_RALT, 0x14)][..]));
        // German '^' is dead-key sequence: KEY_GRAVE + KEY_SPACE
        assert_eq!(de.lookup_char('^'), Some(&[(0, 0x35), (0, 0x2c)][..]));
    }
}
