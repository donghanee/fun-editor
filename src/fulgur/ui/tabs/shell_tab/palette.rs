//! xterm 256-color palette resolved against the active theme.
use gpui_kit::{Hsla, Rgba};

/// The 16 ANSI colors, close to xterm's defaults.
const ANSI: [u32; 16] = [
    0x00_00_00, 0xcd_31_31, 0x0d_bc_79, 0xe5_e5_10, 0x24_72_c8, 0xbc_3f_bc, 0x11_a8_cd, 0xe5_e5_e5,
    0x66_66_66, 0xf1_4c_4c, 0x23_d1_8b, 0xf5_f5_43, 0x3b_8e_ea, 0xd6_70_d6, 0x29_b8_db, 0xff_ff_ff,
];

fn rgb(r: u8, g: u8, b: u8) -> Hsla {
    Rgba {
        r: f32::from(r) / 255.,
        g: f32::from(g) / 255.,
        b: f32::from(b) / 255.,
        a: 1.,
    }
    .into()
}

/// Resolve an indexed color (0-255).
fn indexed(index: u8) -> Hsla {
    match index {
        0..=15 => {
            let [_, r, g, b] = ANSI[usize::from(index)].to_be_bytes();
            rgb(r, g, b)
        }
        16..=231 => {
            let i = index - 16;
            let level = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
            rgb(level(i / 36), level((i / 6) % 6), level(i % 6))
        }
        232..=255 => {
            let v = 8 + (index - 232) * 10;
            rgb(v, v, v)
        }
    }
}

/// Resolve a cell color, or `None` for the theme default.
pub(super) fn color(color: vt100::Color) -> Option<Hsla> {
    match color {
        vt100::Color::Default => None,
        vt100::Color::Idx(index) => Some(indexed(index)),
        vt100::Color::Rgb(r, g, b) => Some(rgb(r, g, b)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indexed_colors_cover_ansi_cube_and_grays() {
        assert_eq!(color(vt100::Color::Default), None);
        assert_eq!(color(vt100::Color::Idx(1)), Some(rgb(0xcd, 0x31, 0x31)));
        assert_eq!(color(vt100::Color::Idx(16)), Some(rgb(0, 0, 0)));
        assert_eq!(color(vt100::Color::Idx(231)), Some(rgb(255, 255, 255)));
        assert_eq!(color(vt100::Color::Idx(232)), Some(rgb(8, 8, 8)));
        assert_eq!(color(vt100::Color::Rgb(1, 2, 3)), Some(rgb(1, 2, 3)));
    }
}
