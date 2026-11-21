//! Font settings validated before application reconfiguration.
extern crate alloc;
use alloc::{string::String, vec::Vec};
pub const KEYS: &[&str] = &["font-family", "font-size", "font-feature"];
#[derive(Debug, Clone, PartialEq)]
pub struct FontConfig {
    pub family: String,
    pub families: Vec<String>,
    pub size: f32,
    pub features: Vec<(String, u32)>,
    /// `v7-font-antialias`: false draws monochrome glyph masks fully on or off.
    pub antialias: bool,
}
impl Default for FontConfig {
    fn default() -> Self {
        Self {
            family: String::new(),
            families: Vec::new(),
            size: 12.0,
            features: Vec::new(),
            antialias: true,
        }
    }
}
impl FontConfig {
    pub fn set(&mut self, key: &str, value: &str) -> bool {
        match key {
            "font-family" => {
                if value.is_empty() {
                    self.families.clear();
                    self.family.clear();
                } else {
                    if self.families.len() >= 256 {
                        return false;
                    }
                    if self.families.is_empty() {
                        self.family = value.into();
                    }
                    self.families.push(value.into());
                }
            }
            "font-size" => {
                let Ok(size) = (if value.is_empty() { "12" } else { value }).parse::<f32>() else {
                    return false;
                };
                if !size.is_finite() || !(1.0..=128.0).contains(&size) {
                    return false;
                }
                self.size = size;
            }
            "font-feature" => {
                if value.is_empty() {
                    self.features.clear();
                    return true;
                }
                let (tag, enabled) = value.split_once('=').unwrap_or((value, "1"));
                let (tag, enabled) = tag.strip_prefix('-').map_or((tag, enabled), |t| (t, "0"));
                let tag = tag.strip_prefix('+').unwrap_or(tag);
                if tag.len() != 4 || !tag.bytes().all(|b| b.is_ascii_alphanumeric()) {
                    return false;
                }
                let Ok(enabled) = enabled.parse() else {
                    return false;
                };
                if self.features.len() >= 256 {
                    return false;
                }
                self.features.push((tag.into(), enabled));
            }
            _ => return false,
        }
        true
    }
}
