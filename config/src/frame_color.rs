//! The window frame color chosen from the title bar palette button.
//!
//! The choice tints the title bar and draws a matching border around the
//! window. It applies to every window and is saved to the data directory so
//! that it survives restarts.

use crate::{Config, ConfigHandle, Dimension, RgbaColor, DATA_DIR};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Width of the colored border drawn around the window
pub const FRAME_BORDER_PIXELS: f32 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameColor {
    /// Stable identifier written to the state file
    pub key: &'static str,
    /// Name shown in the palette menu
    pub label: &'static str,
    pub rgb: (u8, u8, u8),
}

/// Muted tones that sit alongside the bundled dark themes. Clay, Sand and
/// Oat follow Claude's warm terracotta and paper colors.
pub const FRAME_COLORS: &[FrameColor] = &[
    FrameColor {
        key: "clay",
        label: "Clay",
        rgb: (0xb5, 0x65, 0x4a),
    },
    FrameColor {
        key: "sand",
        label: "Sand",
        rgb: (0xa8, 0x95, 0x7a),
    },
    FrameColor {
        key: "oat",
        label: "Oat",
        rgb: (0x8a, 0x81, 0x72),
    },
    FrameColor {
        key: "sage",
        label: "Sage",
        rgb: (0x7a, 0x8b, 0x6f),
    },
    FrameColor {
        key: "teal-slate",
        label: "Teal slate",
        rgb: (0x5f, 0x7f, 0x80),
    },
    FrameColor {
        key: "dusk-blue",
        label: "Dusk blue",
        rgb: (0x5e, 0x70, 0x88),
    },
    FrameColor {
        key: "plum",
        label: "Plum",
        rgb: (0x7e, 0x6a, 0x84),
    },
    FrameColor {
        key: "charcoal",
        label: "Charcoal",
        rgb: (0x3b, 0x39, 0x36),
    },
];

/// Value saved when the theme's own title bar is selected
const DEFAULT_KEY: &str = "default";

/// Dark text, from Claude's near-black ink
const DARK_TEXT: (u8, u8, u8) = (0x1f, 0x1e, 0x1d);
/// Light text, from Claude's off-white paper
const LIGHT_TEXT: (u8, u8, u8) = (0xf4, 0xf3, 0xee);
/// Inactive windows blend their frame color toward this dark grey
const INACTIVE_BLEND: (u8, u8, u8) = (0x2e, 0x2e, 0x33);

/// None until first use; then Some(selection) where a selection of None
/// means the theme's default title bar
static SELECTED: Mutex<Option<Option<FrameColor>>> = Mutex::new(None);

fn state_file() -> PathBuf {
    DATA_DIR.join("frame-color")
}

pub fn frame_color_by_key(key: &str) -> Option<FrameColor> {
    FRAME_COLORS.iter().copied().find(|c| c.key == key)
}

fn load_from(path: &Path) -> Option<FrameColor> {
    match std::fs::read_to_string(path) {
        Ok(contents) => {
            let key = contents.trim();
            if key == DEFAULT_KEY || key.is_empty() {
                return None;
            }
            let color = frame_color_by_key(key);
            if color.is_none() {
                log::warn!("Ignoring unknown frame color {key:?} in {}", path.display());
            }
            color
        }
        Err(err) => {
            if err.kind() != std::io::ErrorKind::NotFound {
                log::warn!("Unable to read {}: {:#}", path.display(), err);
            }
            None
        }
    }
}

fn save_to(path: &Path, color: Option<FrameColor>) -> anyhow::Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("no frame color data directory"))?;
    crate::create_user_owned_dirs(dir)?;
    let key = color.map(|c| c.key).unwrap_or(DEFAULT_KEY);
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(key.as_bytes())?;
    file.flush()?;
    file.persist(path)?;
    Ok(())
}

/// Returns the frame color in effect, or None for the theme's default
pub fn selected_frame_color() -> Option<FrameColor> {
    let mut selected = SELECTED.lock().unwrap();
    *selected.get_or_insert_with(|| load_from(&state_file()))
}

/// Saves and activates a frame color. Windows pick it up the next time they
/// apply their config, through `with_frame_color`.
pub fn set_frame_color(color: Option<FrameColor>) -> anyhow::Result<()> {
    SELECTED.lock().unwrap().replace(color);
    save_to(&state_file(), color)
}

fn blend(a: (u8, u8, u8), b: (u8, u8, u8), amount_of_b: f32) -> (u8, u8, u8) {
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * amount_of_b).round() as u8;
    (mix(a.0, b.0), mix(a.1, b.1), mix(a.2, b.2))
}

fn relative_luminance((r, g, b): (u8, u8, u8)) -> f32 {
    let channel = |c: u8| {
        let c = c as f32 / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
}

fn contrast_ratio(a: (u8, u8, u8), b: (u8, u8, u8)) -> f32 {
    let (la, lb) = (relative_luminance(a), relative_luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Picks whichever of the dark or light text colors reads better on `bg`
pub fn text_color_for(bg: (u8, u8, u8)) -> (u8, u8, u8) {
    if contrast_ratio(bg, DARK_TEXT) >= contrast_ratio(bg, LIGHT_TEXT) {
        DARK_TEXT
    } else {
        LIGHT_TEXT
    }
}

impl FrameColor {
    pub fn active_bg(&self) -> (u8, u8, u8) {
        self.rgb
    }

    /// A dimmer version of the color for windows without focus
    pub fn inactive_bg(&self) -> (u8, u8, u8) {
        blend(self.rgb, INACTIVE_BLEND, 0.45)
    }

    fn hover_bg(&self) -> (u8, u8, u8) {
        if text_color_for(self.rgb) == DARK_TEXT {
            blend(self.rgb, (0xff, 0xff, 0xff), 0.2)
        } else {
            blend(self.rgb, (0, 0, 0), 0.2)
        }
    }
}

/// Returns `config` with the chosen frame color applied, or unchanged when
/// the theme's default title bar is selected. The color is applied here,
/// after the Lua config has loaded, so that changing it never needs a
/// reload: a reload would fail, and leave the old color, whenever the
/// user's config file has an error.
pub fn with_frame_color(config: ConfigHandle) -> ConfigHandle {
    let Some(color) = selected_frame_color() else {
        return config;
    };
    let mut tinted = (*config.config).clone();
    tinted.apply_frame_color(color);
    ConfigHandle {
        config: Arc::new(tinted),
        generation: config.generation,
    }
}

impl Config {
    /// Tints the title bar and adds a matching window border
    fn apply_frame_color(&mut self, color: FrameColor) {
        let rgba = |c: (u8, u8, u8)| -> RgbaColor { c.into() };
        let active = color.active_bg();
        let inactive = color.inactive_bg();
        let frame = &mut self.window_frame;

        frame.active_titlebar_bg = rgba(active);
        frame.active_titlebar_fg = rgba(text_color_for(active));
        frame.inactive_titlebar_bg = rgba(inactive);
        frame.inactive_titlebar_fg = rgba(text_color_for(inactive));
        frame.active_titlebar_border_bottom = rgba(active);
        frame.inactive_titlebar_border_bottom = rgba(inactive);
        frame.button_bg = rgba(active);
        frame.button_fg = rgba(text_color_for(active));
        frame.button_hover_bg = rgba(color.hover_bg());
        frame.button_hover_fg = rgba(text_color_for(color.hover_bg()));

        frame.border_left_width = Dimension::Pixels(FRAME_BORDER_PIXELS);
        frame.border_right_width = Dimension::Pixels(FRAME_BORDER_PIXELS);
        frame.border_top_height = Dimension::Pixels(FRAME_BORDER_PIXELS);
        frame.border_bottom_height = Dimension::Pixels(FRAME_BORDER_PIXELS);
        frame.border_left_color = Some(rgba(active));
        frame.border_right_color = Some(rgba(active));
        frame.border_top_color = Some(rgba(active));
        frame.border_bottom_color = Some(rgba(active));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_color_survives_reload() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("frame-color");
        let sage = frame_color_by_key("sage").unwrap();
        save_to(&path, Some(sage)).unwrap();
        assert_eq!(load_from(&path), Some(sage));
        save_to(&path, None).unwrap();
        assert_eq!(load_from(&path), None);
    }

    #[test]
    fn missing_or_unknown_file_means_default() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("frame-color");
        assert_eq!(load_from(&path), None);
        std::fs::write(&path, "chartreuse").unwrap();
        assert_eq!(load_from(&path), None);
    }

    #[test]
    fn text_is_readable_on_every_color() {
        for color in FRAME_COLORS {
            for bg in [color.active_bg(), color.inactive_bg()] {
                let text = text_color_for(bg);
                // Title bar text is large UI text, so the 3:1 large text
                // contrast level applies
                assert!(
                    contrast_ratio(bg, text) >= 3.0,
                    "{} text contrast {} too low",
                    color.label,
                    contrast_ratio(bg, text)
                );
            }
        }
    }
}
