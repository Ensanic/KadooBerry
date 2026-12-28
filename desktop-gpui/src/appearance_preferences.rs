//! Native equivalents of the reference desktop appearance preferences.
use crate::design::{Accent, Locale, Palette};
use gpui::Hsla;
use kadooberry::Client;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Logo {
    #[default]
    Automatic,
    English,
    Persian,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct AppearancePreferences {
    pub accent: Accent,
    pub hue: u16,
    pub scale: u16,
    pub logo: Logo,
    pub simple: bool,
    pub contrast: bool,
    pub reduce_motion: bool,
    pub mini_traffic_first: bool,
    pub mini_hide_map: bool,
    pub mini_hide_name: bool,
}
impl Default for AppearancePreferences {
    fn default() -> Self {
        Self {
            accent: Accent::Berry,
            hue: 260,
            scale: 100,
            logo: Logo::Automatic,
            simple: false,
            contrast: false,
            reduce_motion: false,
            mini_traffic_first: false,
            mini_hide_map: false,
            mini_hide_name: false,
        }
    }
}
impl AppearancePreferences {
    const FILE: &str = "ui-appearance.json";

    pub fn load(client: &Client) -> Result<Self, String> {
        let file = client.native_ui_directory()?.join(Self::FILE);
        match std::fs::read(file) {
            Ok(data) => {
                let mut value: Self =
                    serde_json::from_slice(&data).map_err(|error| error.to_string())?;
                value.hue = value.hue.min(359);
                if ![100, 110, 125].contains(&value.scale) {
                    value.scale = 100;
                }
                Ok(value)
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error.to_string()),
        }
    }

    pub fn save(self, client: &Client) -> Result<(), String> {
        let folder = client.native_ui_directory()?;
        let data = serde_json::to_vec(&self).map_err(|error| error.to_string())?;
        crate::settings_guard::save_file(&folder, Self::FILE, &data)
    }

    pub fn palette(self, dark: bool) -> Palette {
        let mut p = Palette::new(dark);
        if self.accent == Accent::Custom {
            let rgba = Hsla {
                h: f32::from(self.hue) / 360.,
                s: 0.65,
                l: if dark { 0.78 } else { 0.30 },
                a: 1.,
            }
            .to_rgb();
            let channels = [rgba.r, rgba.g, rgba.b].map(|value| (value * 255.).round() as u32);
            p = p.with_primary((channels[0] << 16) | (channels[1] << 8) | channels[2]);
        } else {
            p = p.accent(self.accent);
        }
        p.logo_locale = match self.logo {
            Logo::Automatic => None,
            Logo::English => Some(Locale::English),
            Logo::Persian => Some(Locale::Persian),
        };
        p.reduce_motion = self.reduce_motion;
        p.simple = self.simple;
        if self.contrast {
            let [text, muted, line, strong, primary, on] = if dark {
                [0xffffff, 0xe3def3, 0x91899f, 0xd4cce6, 0xd7c3ff, 0x190b32]
            } else {
                [0x110d20, 0x39354a, 0x706b7a, 0x50475f, 0x5020a4, 0xffffff]
            };
            p = p.with_primary(primary);
            p.text = text;
            p.muted = muted;
            p.line = line;
            p.line_strong = strong;
            p.on_primary = on;
            p.contrast = true;
        }
        p
    }
}

#[cfg(test)]
mod tests {
    use super::{Accent, AppearancePreferences};
    #[test]
    fn exact_contrast_tokens_override_the_chosen_accent() {
        let appearance = AppearancePreferences {
            accent: Accent::Pine,
            contrast: true,
            ..Default::default()
        };
        assert_eq!(appearance.palette(false).primary, 0x5020a4);
        assert_eq!(appearance.palette(true).primary, 0xd7c3ff);
        assert!(appearance.palette(true).contrast);
    }
}
