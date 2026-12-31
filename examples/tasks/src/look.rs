//! The colors of Aratu: a red claw on a yellow ground, which is of wine in the dark.

use std::f32::consts::PI;

use aratu::prelude::*;

pub(crate) const THEME: Theme = Theme {
    light: Colors {
        background: Rgba::hex(0xfff7ec),
        surface: Rgba::hex(0xffffff),
        field: Rgba::hex(0xf8e7d3),
        border: Rgba::hex(0xefd8bf),
        text: Rgba::hex(0x1c070f),
        muted_text: Rgba::hex(0x7a5348),
        accent: Rgba::hex(0xd92c1a),
        on_accent: Rgba::hex(0xffffff),
        danger: Rgba::hex(0xa8102e),
    },
    dark: Colors {
        background: Rgba::hex(0x1d040a),
        surface: Rgba::hex(0x2f0d15),
        field: Rgba::hex(0x3d141d),
        border: Rgba::hex(0x55222c),
        text: Rgba::hex(0xfff3e4),
        muted_text: Rgba::hex(0xd0a498),
        accent: Rgba::hex(0xffb03a),
        on_accent: Rgba::hex(0x26040d),
        danger: Rgba::hex(0xff8375),
    },
    radius: 14.0,
};

const GROUND: [u32; 3] = [0xffe07a, 0xffbd3a, 0xff8a1f];
const DARK_GROUND: [u32; 3] = [0x26040d, 0x560d12, 0xa81e13];
const GROUND_ANGLE: f32 = 170.0 / 180.0 * PI;

pub(crate) fn ground() -> Gradient {
    let colors = match appearance() {
        Appearance::Light => GROUND,
        Appearance::Dark => DARK_GROUND,
    };
    Gradient::new(colors.map(Rgba::hex)).angle(GROUND_ANGLE)
}
