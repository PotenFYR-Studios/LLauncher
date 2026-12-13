//! Colour palettes.
//!
//! `Prefs::theme` holds the id of the active one; `src/ui/view.rs` copies it
//! into the Slint `Theme` global. All four are dark on purpose: the window is
//! read next to a game, and the light-on-dark tokens (accent text, chips over
//! surfaces) are what the pages are built for.
//!
//! Each palette keeps the same roles, so a page never needs to know which one
//! is active: `accent` is the one loud colour, `cyan`/`violet` are support,
//! `good`/`warn`/`bad` are state, and `on-accent` is whatever text stays
//! readable on a filled accent button.

/// One palette. Colours are `0xRRGGBB`.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub id: &'static str,
    pub label: &'static str,
    pub note: &'static str,
    pub bg: u32,
    pub sidebar: u32,
    pub surface: u32,
    pub surface_2: u32,
    pub surface_3: u32,
    pub hover: u32,
    pub line: u32,
    pub line_strong: u32,
    pub text: u32,
    pub text_dim: u32,
    pub muted: u32,
    pub faint: u32,
    pub accent: u32,
    pub cyan: u32,
    pub violet: u32,
    pub orange: u32,
    pub good: u32,
    pub warn: u32,
    pub bad: u32,
    pub well: u32,
    /// Text on a filled accent. White only where the accent is dark enough:
    /// #ff4f8b against white is 3.1:1, which fails AA for button-sized text,
    /// so the lighter accents get near-black labels instead.
    pub on_accent: u32,
}

pub const NEON: Palette = Palette {
    id: "neon",
    label: "Neon",
    note: "Hot pink over near-black. The default.",
    bg: 0x0c0d11,
    sidebar: 0x101116,
    surface: 0x15161c,
    surface_2: 0x1a1c23,
    surface_3: 0x21242d,
    hover: 0x262a34,
    line: 0x24272f,
    line_strong: 0x33363f,
    text: 0xeceef2,
    text_dim: 0xb3b7c2,
    muted: 0x8f94a1,
    faint: 0x6b7080,
    accent: 0xff4f8b,
    cyan: 0x7cb8ff,
    violet: 0x9b7bff,
    orange: 0xffa24a,
    good: 0x3ddc97,
    warn: 0xffbf47,
    bad: 0xff5470,
    well: 0x06070c,
    on_accent: 0x1a0410,
};

pub const AURORA: Palette = Palette {
    id: "aurora",
    label: "Aurora",
    note: "Cool blue and teal, for late nights.",
    bg: 0x080b12,
    sidebar: 0x0b1018,
    surface: 0x101724,
    surface_2: 0x141c2b,
    surface_3: 0x1b2436,
    hover: 0x223049,
    line: 0x1c2740,
    line_strong: 0x2b3b59,
    text: 0xe9f1fb,
    text_dim: 0xa9bad2,
    muted: 0x8294ad,
    faint: 0x5c6b82,
    accent: 0x4ea8ff,
    cyan: 0x6fe3d2,
    violet: 0xa78bfa,
    orange: 0xffb066,
    good: 0x46e0a8,
    warn: 0xffc857,
    bad: 0xff6b81,
    well: 0x05080e,
    on_accent: 0x04121f,
};

pub const EMBER: Palette = Palette {
    id: "ember",
    label: "Ember",
    note: "Warm orange over charred brown.",
    bg: 0x0f0b0a,
    sidebar: 0x14100e,
    surface: 0x1a1412,
    surface_2: 0x201917,
    surface_3: 0x2a211d,
    hover: 0x332823,
    line: 0x2b2320,
    line_strong: 0x3d322c,
    text: 0xf6ece8,
    text_dim: 0xc6b3aa,
    muted: 0x9c877c,
    faint: 0x6f5e55,
    accent: 0xff7a45,
    cyan: 0x7dd3fc,
    violet: 0xc084fc,
    orange: 0xffb347,
    good: 0x6ee7a8,
    warn: 0xffc857,
    bad: 0xff5a5f,
    well: 0x0a0706,
    on_accent: 0x1a0a03,
};

pub const GRAPHITE: Palette = Palette {
    id: "graphite",
    label: "Graphite",
    note: "No colour at all: white on grey.",
    bg: 0x0b0b0d,
    sidebar: 0x0e0e11,
    surface: 0x141417,
    surface_2: 0x191a1e,
    surface_3: 0x212227,
    hover: 0x2a2b31,
    line: 0x232429,
    line_strong: 0x3a3b42,
    text: 0xf2f2f4,
    text_dim: 0xb6b7bd,
    muted: 0x8f9098,
    faint: 0x6a6b72,
    accent: 0xeceef2,
    cyan: 0xb9c0cc,
    violet: 0xc9c4d6,
    orange: 0xd8cbbe,
    good: 0x9fe3b8,
    warn: 0xe3d3a1,
    bad: 0xf0a0a8,
    well: 0x070708,
    on_accent: 0x101014,
};

pub const PALETTES: &[Palette] = &[NEON, AURORA, EMBER, GRAPHITE];

pub fn find(id: &str) -> &'static Palette {
    PALETTES.iter().find(|p| p.id == id).unwrap_or(&PALETTES[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_palette_is_listed_once_and_resolves() {
        for p in PALETTES {
            assert_eq!(PALETTES.iter().filter(|q| q.id == p.id).count(), 1, "{}", p.id);
            assert_eq!(find(p.id).label, p.label);
        }
        assert_eq!(find("nonsense").id, NEON.id);
    }

    #[test]
    fn text_stays_readable_on_every_surface() {
        fn luma(v: u32) -> f64 {
            let f = |c: u32| {
                let c = c as f64 / 255.0;
                if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * f(v >> 16) + 0.7152 * f((v >> 8) & 0xff) + 0.0722 * f(v & 0xff)
        }
        fn contrast(a: u32, b: u32) -> f64 {
            let (x, y) = (luma(a), luma(b));
            (x.max(y) + 0.05) / (x.min(y) + 0.05)
        }
        for p in PALETTES {
            // Body text and the filled-button label must pass AA (4.5:1).
            assert!(contrast(p.text, p.bg) >= 4.5, "{}: text on bg", p.id);
            assert!(contrast(p.text, p.surface) >= 4.5, "{}: text on surface", p.id);
            assert!(contrast(p.text_dim, p.surface) >= 4.5, "{}: dim on surface", p.id);
            assert!(contrast(p.on_accent, p.accent) >= 4.5, "{}: label on accent", p.id);
            // Secondary text only has to be legible, not AA (12px hints).
            assert!(contrast(p.muted, p.surface) >= 3.0, "{}: muted on surface", p.id);
            assert!(contrast(p.faint, p.surface) >= 2.2, "{}: faint on surface", p.id);
        }
    }
}
