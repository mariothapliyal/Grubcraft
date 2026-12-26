//! That the team colours stay apart and the theme's text can be read:
//! computed, with the Machado (2009) simulation of colour blindness, CIE76
//! distance and the WCAG contrast ratio.

use crate::Color;
use crate::lobby::{COLORBLIND_COLORS, MAX_PLAYERS};
use crate::ui::theme;

/// Full-strength matrices, on linear RGB.
const PROTANOPIA: [[f64; 3]; 3] = [
    [0.152_286, 1.052_583, -0.204_868],
    [0.114_503, 0.786_281, 0.099_216],
    [-0.003_882, -0.048_116, 1.051_998],
];
const DEUTERANOPIA: [[f64; 3]; 3] = [
    [0.367_322, 0.860_646, -0.227_968],
    [0.280_085, 0.672_501, 0.047_413],
    [-0.011_820, 0.042_940, 0.968_881],
];
const NORMAL: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

fn linear(c: u8) -> f64 {
    let v = f64::from(c) / 255.0;
    if v <= 0.040_45 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// CIE L*a*b* of `rgb` as seen through `m`.
fn lab(rgb: [u8; 3], m: &[[f64; 3]; 3]) -> [f64; 3] {
    let v = rgb.map(linear);
    let [r, g, b] = m.map(|row| (row[0] * v[0] + row[1] * v[1] + row[2] * v[2]).clamp(0.0, 1.0));
    let f = |t: f64| {
        if t > 0.008_856 {
            t.cbrt()
        } else {
            7.787 * t + 16.0 / 116.0
        }
    };
    let x = f((0.412_456 * r + 0.357_576 * g + 0.180_437 * b) / 0.950_47);
    let y = f(0.212_673 * r + 0.715_152 * g + 0.072_175 * b);
    let z = f((0.019_334 * r + 0.119_192 * g + 0.950_304 * b) / 1.088_83);
    [116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z)]
}

/// The least distance between any two of the six.
fn closest(m: &[[f64; 3]; 3]) -> f64 {
    let seen = COLORBLIND_COLORS.map(|(_, c)| lab(c, m));
    let mut least = f64::MAX;
    for i in 0..MAX_PLAYERS {
        for j in i + 1..MAX_PLAYERS {
            let d: f64 = (0..3).map(|k| (seen[i][k] - seen[j][k]).powi(2)).sum();
            least = least.min(d.sqrt());
        }
    }
    least
}

pub(crate) fn contrast(a: Color, b: Color) -> f64 {
    let light = |c: Color| 0.212_6 * linear(c[0]) + 0.715_2 * linear(c[1]) + 0.072_2 * linear(c[2]);
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[test]
fn the_colour_blind_team_colours_stay_apart() {
    for (name, m) in [
        ("normal", &NORMAL),
        ("deuteranopia", &DEUTERANOPIA),
        ("protanopia", &PROTANOPIA),
    ] {
        let least = closest(m);
        assert!(least >= 37.0, "{name}: {least:.1}");
    }
}

#[test]
fn the_themes_text_can_be_read_on_its_grounds() {
    let pairs = [
        ("ink on a panel", theme::INK, theme::PANEL),
        ("ink on leather", theme::INK, theme::LEATHER),
        ("ink on cloth", theme::INK, theme::CLOTH),
        ("ink on hot cloth", theme::INK, theme::CLOTH_HOT),
        ("ink on pressed cloth", theme::INK, theme::CLOTH_DOWN),
        ("ink on a field", theme::INK, theme::FIELD),
        ("muted on the ground", theme::INK_MUTED, theme::GROUND),
        ("muted on leather", theme::INK_MUTED, theme::LEATHER),
        ("muted on a panel", theme::MUTED, theme::PANEL),
        ("madder on leather", theme::MADDER_INK, theme::LEATHER),
        ("woad on leather", theme::WOAD_INK, theme::LEATHER),
        ("good on leather", theme::GOOD_INK, theme::LEATHER),
        ("bad on leather", theme::BAD_INK, theme::LEATHER),
        ("wavering on leather", theme::WAVER_INK, theme::LEATHER),
        ("gold on leather", theme::GOLD, theme::LEATHER),
        ("grub on leather", theme::GRUB, theme::LEATHER),
        ("marrow on leather", theme::MARROW, theme::LEATHER),
        ("linen on madder", theme::LINEN, theme::PRIMARY),
    ];
    for (name, ink, ground) in pairs {
        let ratio = contrast(ink, ground);
        assert!(ratio >= 4.5, "{name}: {ratio:.2}");
    }
}
