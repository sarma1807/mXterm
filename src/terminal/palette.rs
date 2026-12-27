//! Terminal colours for the light and dark themes.

use gtk::gdk::RGBA;
use vte::prelude::*;

pub struct Palette {
    foreground: u32,
    background: u32,
    /// The 16 ANSI colours: black, red, green, yellow, blue, magenta, cyan,
    /// white, then their bright versions.
    ansi: [u32; 16],
}

pub const DARK: Palette = Palette {
    foreground: 0xdedede,
    background: 0x1e1e1e,
    ansi: [
        0x2e2e2e, 0xf0736b, 0x57c785, 0xd9b04c, 0x6ea8f7, 0xd58be8, 0x4fc4cf, 0xc8c8c8, 0x8a8a8a,
        0xff8f87, 0x7ddfa3, 0xf0cb6b, 0x93c0ff, 0xe8a9f5, 0x7bdde6, 0xffffff,
    ],
};

/// "White" text would vanish on a white background, so both whites are greys.
pub const LIGHT: Palette = Palette {
    foreground: 0x1e1e1e,
    background: 0xffffff,
    ansi: [
        0x1e1e1e, 0xb3261e, 0x1a7038, 0x7d5700, 0x1c5fb8, 0x8b3aa3, 0x0f6a75, 0x6b6b6b, 0x5e5e5e,
        0xc7362d, 0x23803f, 0x8c6200, 0x2f6fd0, 0xa04bb8, 0x177a86, 0x757575,
    ],
};

impl Palette {
    pub fn for_theme(dark: bool) -> &'static Self {
        if dark { &DARK } else { &LIGHT }
    }

    pub fn apply(&self, terminal: &vte::Terminal) {
        let ansi = self.ansi.map(rgba);
        terminal.set_colors(
            Some(&rgba(self.foreground)),
            Some(&rgba(self.background)),
            &ansi.each_ref()[..],
        );
    }
}

fn rgba(hex: u32) -> RGBA {
    let channel = |shift: u32| ((hex >> shift) & 0xff) as f32 / 255.0;
    RGBA::new(channel(16), channel(8), channel(0), 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG 2 contrast ratio.
    fn contrast(a: u32, b: u32) -> f64 {
        let luminance = |hex: u32| {
            let channel = |shift: u32| {
                let value = f64::from((hex >> shift) & 0xff) / 255.0;
                if value <= 0.04045 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
        };
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn text_is_readable_in_both_themes() {
        for (name, palette) in [("dark", &DARK), ("light", &LIGHT)] {
            assert!(contrast(palette.foreground, palette.background) >= 7.0, "{name}");
            for (index, color) in palette.ansi.iter().enumerate() {
                // ANSI black on a dark background is meant to be faint.
                if name == "dark" && index == 0 {
                    continue;
                }
                let ratio = contrast(*color, palette.background);
                assert!(ratio >= 4.5, "{name} colour {index} has contrast {ratio:.2}");
            }
        }
    }
}
