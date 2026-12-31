//! The colors of Aratu.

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
