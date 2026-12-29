use crate::app::HotkeyAction;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutKey {
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ShortcutBinding {
    pub modifiers: Vec<String>,
    pub input: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortcutBindings {
    pub accept: ShortcutBinding,
    pub decline: ShortcutBinding,
}

impl TryFrom<String> for ShortcutBinding {
    type Error = ShortcutError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}
impl From<ShortcutBinding> for String {
    fn from(key: ShortcutBinding) -> String {
        key.canonical()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ChampionSlot {
    #[serde(default)]
    pub pick_id: Option<i32>,
    #[serde(default)]
    pub ban_id: Option<i32>,
    pub pick: String,
    pub ban: String,
    pub select: ShortcutBinding,
    pub confirm: ShortcutBinding,
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct HotkeyPreferences {
    pub accept: ShortcutBinding,
    pub decline: ShortcutBinding,
    pub slots: [ChampionSlot; 5],
    // Keep the active slots in the original location for V2 compatibility.
    #[serde(default)]
    pub active_role: usize,
    #[serde(default)]
    other_roles: std::collections::BTreeMap<usize, [ChampionSlot; 5]>,
}
impl HotkeyPreferences {
    pub fn from_ready(accept: ShortcutBinding, decline: ShortcutBinding) -> Self {
        Self {
            accept,
            decline,
            active_role: 0,
            other_roles: Default::default(),
            slots: std::array::from_fn(|i| {
                let select = ShortcutBinding::parse(&format!("Ctrl+{}", i + 1)).unwrap();
                ChampionSlot {
                    pick_id: None,
                    ban_id: None,
                    pick: String::new(),
                    ban: String::new(),
                    confirm: select.clone(),
                    select,
                }
            }),
        }
    }
    pub const ROLES: [&'static str; 6] = ["Default", "Top", "Jungle", "Mid", "Bot", "Support"];

    pub fn switch_role(&mut self, role: usize) {
        if role == self.active_role || role >= Self::ROLES.len() {
            return;
        }
        let next = self
            .other_roles
            .remove(&role)
            .unwrap_or_else(|| Self::from_ready(self.accept.clone(), self.decline.clone()).slots);
        self.other_roles
            .insert(self.active_role, std::mem::replace(&mut self.slots, next));
        self.active_role = role;
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.accept.overlaps(&self.decline) {
            return Err("Accept and Decline need different keys or mouse buttons.".into());
        }
        if self.active_role >= Self::ROLES.len() || self.other_roles.contains_key(&self.active_role)
        {
            return Err("Invalid active profile.".into());
        }
        Self::validate_slots(&self.slots)?;
        for (role, slots) in &self.other_roles {
            let name = Self::ROLES.get(*role).ok_or("Unknown role.")?;
            Self::validate_slots(slots).map_err(|e| format!("{name} · {e}"))?;
        }
        Ok(())
    }

    fn validate_slots(slots: &[ChampionSlot; 5]) -> Result<(), String> {
        for (i, slot) in slots.iter().enumerate() {
            for (name, id) in [(&slot.pick, slot.pick_id), (&slot.ban, slot.ban_id)] {
                if name.len() > 128
                    || name.chars().any(char::is_control)
                    || id.is_some_and(|id| id <= 0 || name.trim().is_empty())
                {
                    return Err(format!("Invalid champion in slot {}", i + 1));
                }
            }
            if slot.select.overlaps(&slot.confirm) && !slot.select.same_chord(&slot.confirm) {
                return Err(format!(
                    "Slot {} needs identical shortcuts or different keys.",
                    i + 1
                ));
            }
            for (j, other) in slots[..i].iter().enumerate() {
                if [&slot.select, &slot.confirm]
                    .iter()
                    .any(|key| key.overlaps(&other.select) || key.overlaps(&other.confirm))
                {
                    return Err(format!(
                        "Slots {} and {} overlap. Choose different keys.",
                        j + 1,
                        i + 1
                    ));
                }
            }
        }
        Ok(())
    }
}
impl ShortcutBinding {
    // The matcher accepts extra modifiers and ignores them on mouse inputs.
    // Thus Ctrl+1 and Ctrl+Shift+1 both match the latter chord.
    fn overlaps(&self, other: &Self) -> bool {
        self.input == other.input
            || matches!((binding_virtual_key(&self.input), binding_virtual_key(&other.input)), (Some(a),Some(b)) if a==b)
    }

    fn same_chord(&self, other: &Self) -> bool {
        self.overlaps(other)
            && self.modifiers.len() == other.modifiers.len()
            && self.modifiers.iter().all(|m| other.modifiers.contains(m))
    }
}

impl ShortcutBindings {
    pub fn new(accept: ShortcutBinding, decline: ShortcutBinding) -> Result<Self, ShortcutError> {
        if accept == decline {
            return Err(ShortcutError::Duplicate);
        }
        Ok(Self { accept, decline })
    }

    pub fn action_for_keyboard(
        &self,
        virtual_key: u32,
        modifiers: &[&str],
    ) -> Option<HotkeyAction> {
        if self.accept.matches_keyboard(virtual_key, modifiers) {
            Some(HotkeyAction::Accept)
        } else if self.decline.matches_keyboard(virtual_key, modifiers) {
            Some(HotkeyAction::Decline)
        } else {
            None
        }
    }
    pub fn action_for_mouse(&self, button: &str) -> Option<HotkeyAction> {
        if self.accept.matches_mouse(button) {
            Some(HotkeyAction::Accept)
        } else if self.decline.matches_mouse(button) {
            Some(HotkeyAction::Decline)
        } else {
            None
        }
    }
}

impl ShortcutBinding {
    pub fn canonical(&self) -> String {
        let mut parts = self
            .modifiers
            .iter()
            .map(|modifier| match modifier.as_str() {
                "ctrl" => "Ctrl",
                "alt" => "Alt",
                "shift" => "Shift",
                "win" => "Win",
                other => other,
            })
            .map(str::to_owned)
            .collect::<Vec<_>>();
        parts.push(self.input.clone());
        parts.join("+")
    }

    pub fn parse(value: &str) -> Result<Self, ShortcutError> {
        let parts: Vec<_> = value
            .split('+')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .collect();
        if parts.is_empty() {
            return Err(ShortcutError::Unsupported(value.to_owned()));
        }
        let input = parts.last().unwrap().to_ascii_uppercase();
        let mut modifiers = Vec::new();
        for modifier in &parts[..parts.len() - 1] {
            let normalized = modifier.to_ascii_lowercase();
            if !matches!(normalized.as_str(), "ctrl" | "alt" | "shift" | "win") {
                return Err(ShortcutError::Unsupported(value.to_owned()));
            }
            if normalized == "win" {
                return Err(ShortcutError::Reserved);
            }
            if modifiers.contains(&normalized) {
                return Err(ShortcutError::Duplicate);
            }
            modifiers.push(normalized);
        }
        let valid_input = input.starts_with('F')
            && input[1..]
                .parse::<u8>()
                .is_ok_and(|n| (1..=12).contains(&n))
            || matches!(
                input.as_str(),
                "MOUSE1" | "MOUSE2" | "MOUSE3" | "MOUSE4" | "MOUSE5"
            )
            || input.len() == 1 && input.chars().next().unwrap().is_ascii_alphanumeric()
            || matches!(
                input.as_str(),
                "HOME"
                    | "END"
                    | "INSERT"
                    | "DELETE"
                    | "PAGEUP"
                    | "PAGEDOWN"
                    | "UP"
                    | "DOWN"
                    | "LEFT"
                    | "RIGHT"
                    | "SPACE"
                    | "TAB"
                    | "SEMICOLON"
                    | "EQUALS"
                    | "COMMA"
                    | "MINUS"
                    | "PERIOD"
                    | "SLASH"
                    | "BACKTICK"
                    | "LBRACKET"
                    | "BACKSLASH"
                    | "RBRACKET"
                    | "QUOTE"
            );
        if !valid_input {
            return Err(ShortcutError::Unsupported(value.to_owned()));
        }
        Ok(Self { modifiers, input })
    }

    pub fn matches_keyboard(&self, virtual_key: u32, modifiers: &[&str]) -> bool {
        let Some(expected) = binding_virtual_key(&self.input) else {
            return false;
        };
        expected == virtual_key
            && self.modifiers.iter().all(|modifier| {
                modifiers
                    .iter()
                    .any(|value| value.eq_ignore_ascii_case(modifier))
            })
    }

    pub fn matches_mouse(&self, button: &str) -> bool {
        let lowered = button.to_ascii_lowercase();
        let normalized = match lowered.as_str() {
            "left" => "MOUSE1",
            "right" => "MOUSE2",
            "middle" => "MOUSE3",
            other => other,
        };
        self.input.eq_ignore_ascii_case(normalized)
    }
}

pub(crate) fn binding_virtual_key(input: &str) -> Option<u32> {
    if input.len() == 1 && input.as_bytes()[0].is_ascii_alphanumeric() {
        return Some(input.as_bytes()[0] as u32);
    }
    if let Some(number) = input
        .strip_prefix('F')
        .and_then(|n| n.parse::<u32>().ok())
        .filter(|n| (1..=12).contains(n))
    {
        return Some(0x6f + number);
    }
    Some(match input {
        "HOME" => 0x24,
        "END" => 0x23,
        "INSERT" => 0x2d,
        "DELETE" => 0x2e,
        "PAGEUP" => 0x21,
        "PAGEDOWN" => 0x22,
        "UP" => 0x26,
        "DOWN" => 0x28,
        "LEFT" => 0x25,
        "RIGHT" => 0x27,
        "SPACE" => 0x20,
        "TAB" => 0x09,
        "SEMICOLON" => 0xba,
        "EQUALS" => 0xbb,
        "COMMA" => 0xbc,
        "MINUS" => 0xbd,
        "PERIOD" => 0xbe,
        "SLASH" => 0xbf,
        "BACKTICK" => 0xc0,
        "LBRACKET" => 0xdb,
        "BACKSLASH" => 0xdc,
        "RBRACKET" => 0xdd,
        "QUOTE" => 0xde,
        _ => return None,
    })
}

impl ShortcutKey {
    pub const fn virtual_key(self) -> u32 {
        match self {
            Self::F1 => 0x70,
            Self::F2 => 0x71,
            Self::F3 => 0x72,
            Self::F4 => 0x73,
            Self::F5 => 0x74,
            Self::F6 => 0x75,
            Self::F7 => 0x76,
            Self::F8 => 0x77,
            Self::F9 => 0x78,
            Self::F10 => 0x79,
            Self::F11 => 0x7A,
            Self::F12 => 0x7B,
        }
    }
    pub fn parse(value: &str) -> Result<Self, ShortcutError> {
        match value.trim().to_ascii_uppercase().as_str() {
            "F1" => Ok(Self::F1),
            "F2" => Ok(Self::F2),
            "F3" => Ok(Self::F3),
            "F4" => Ok(Self::F4),
            "F5" => Ok(Self::F5),
            "F6" => Ok(Self::F6),
            "F7" => Ok(Self::F7),
            "F8" => Ok(Self::F8),
            "F9" => Ok(Self::F9),
            "F10" => Ok(Self::F10),
            "F11" => Ok(Self::F11),
            "F12" => Ok(Self::F12),
            _ => Err(ShortcutError::Unsupported(value.to_owned())),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShortcutConfig {
    pub accept: ShortcutKey,
    pub decline: ShortcutKey,
}

impl Default for ShortcutConfig {
    fn default() -> Self {
        Self {
            accept: ShortcutKey::F1,
            decline: ShortcutKey::F2,
        }
    }
}

impl ShortcutConfig {
    pub fn parse(accept: &str, decline: &str) -> Result<Self, ShortcutError> {
        let config = Self {
            accept: ShortcutKey::parse(accept)?,
            decline: ShortcutKey::parse(decline)?,
        };
        if config.accept == config.decline {
            return Err(ShortcutError::Duplicate);
        }
        Ok(config)
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ShortcutError {
    #[error("unsupported shortcut: {0}")]
    Unsupported(String),
    #[error("accept and decline shortcuts must differ")]
    Duplicate,
    #[error("Windows-logo-key shortcuts are reserved by the operating system")]
    Reserved,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preferences_reject_overlapping_modifier_chords() {
        let key = |s| ShortcutBinding::parse(s).unwrap();
        let mut prefs = HotkeyPreferences::from_ready(key("Ctrl+F1"), key("Ctrl+Shift+F1"));
        assert!(prefs.validate().is_err());
        prefs.decline = key("Shift+F1");
        assert!(prefs.validate().is_err());
        prefs.decline = key("Shift+F2");
        assert!(prefs.validate().is_ok());
        prefs.slots[1].confirm = key("Ctrl+Shift+1");
        assert!(prefs.validate().is_err());
        prefs.slots[1].confirm = key("Ctrl+Shift+2");
        assert!(prefs.validate().is_err());
        prefs.slots[1].confirm = key("Ctrl+F1");
        assert!(prefs.validate().is_ok());
    }

    #[test]
    fn roles_survive_restart_and_migrate_legacy_slots() {
        let mut prefs = HotkeyPreferences::from_ready(
            ShortcutBinding::parse("F3").unwrap(),
            ShortcutBinding::parse("F4").unwrap(),
        );
        prefs.slots[0].pick = "Lux".into();
        let mut legacy = serde_json::to_value(&prefs).unwrap();
        for field in ["active_role", "other_roles"] {
            legacy.as_object_mut().unwrap().remove(field);
        }
        let mut p: HotkeyPreferences = serde_json::from_value(legacy).unwrap();
        p.switch_role(2);
        assert_eq!(p.accept.canonical(), "F3");
        assert!(p.slots[0].pick.is_empty());
        p.slots[0].ban = "Olaf".into();
        p.slots[0].confirm = ShortcutBinding::parse("F7").unwrap();
        let mut restored: HotkeyPreferences =
            serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
        restored.switch_role(0);
        assert_eq!(restored.slots, prefs.slots);
        restored.switch_role(2);
        assert_eq!(restored, p);
        assert!(restored.validate().is_ok());
    }
    #[test]
    fn defaults_are_f1_f2() {
        assert_eq!(
            ShortcutConfig::default(),
            ShortcutConfig::parse("F1", "F2").unwrap()
        );
    }
    #[test]
    fn rejects_duplicates() {
        assert_eq!(
            ShortcutConfig::parse("F3", "f3"),
            Err(ShortcutError::Duplicate)
        );
    }
    #[test]
    fn rejects_unknown_keys() {
        assert!(matches!(
            ShortcutKey::parse("A"),
            Err(ShortcutError::Unsupported(_))
        ));
    }

    #[test]
    fn matches_function_navigation_and_punctuation_keys() {
        assert!(ShortcutBinding::parse("Ctrl+F5")
            .unwrap()
            .matches_keyboard(0x74, &["ctrl"]));
        assert!(ShortcutBinding::parse("Home")
            .unwrap()
            .matches_keyboard(0x24, &[]));
        assert!(ShortcutBinding::parse("Shift+Slash")
            .unwrap()
            .matches_keyboard(0xbf, &["shift"]));
    }

    #[test]
    fn rejects_out_of_range_function_keys() {
        assert!(ShortcutBinding::parse("F13").is_err());
    }
    #[test]
    fn parses_keyboard_combo_and_mouse_button() {
        assert_eq!(ShortcutBinding::parse("Ctrl+Shift+A").unwrap().input, "A");
        assert_eq!(ShortcutBinding::parse("Mouse4").unwrap().input, "MOUSE4");
        assert_eq!(
            ShortcutBinding::parse("Ctrl+Shift+A").unwrap().canonical(),
            "Ctrl+Shift+A"
        );
    }
    #[test]
    fn matches_keyboard_and_mouse_events() {
        let key = ShortcutBinding::parse("Ctrl+Shift+C").unwrap();
        assert!(key.matches_keyboard('C' as u32, &["ctrl", "shift"]));
        assert!(!key.matches_keyboard('C' as u32, &["ctrl"]));
        let mouse = ShortcutBinding::parse("Mouse4").unwrap();
        assert!(mouse.matches_mouse("mouse4"));
    }
    #[test]
    fn maps_events_to_distinct_actions() {
        let bindings = ShortcutBindings::new(
            ShortcutBinding::parse("Ctrl+C").unwrap(),
            ShortcutBinding::parse("Mouse4").unwrap(),
        )
        .unwrap();
        assert_eq!(
            bindings.action_for_keyboard('C' as u32, &["ctrl"]),
            Some(HotkeyAction::Accept)
        );
        assert_eq!(
            bindings.action_for_mouse("Mouse4"),
            Some(HotkeyAction::Decline)
        );
    }

    #[test]
    fn rejects_reserved_windows_shortcuts() {
        assert_eq!(
            ShortcutBinding::parse("Win+F3"),
            Err(ShortcutError::Reserved)
        );
    }

    #[test]
    fn rejects_identical_binding_pair() {
        let binding = ShortcutBinding::parse("Ctrl+F3").unwrap();
        assert_eq!(
            ShortcutBindings::new(binding.clone(), binding),
            Err(ShortcutError::Duplicate)
        );
    }
}
