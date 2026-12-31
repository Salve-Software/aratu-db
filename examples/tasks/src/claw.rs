//! The claw of Aratu, as on the first screen of a new app. It snaps when a task is finished.

use std::f32::consts::PI;

use aratu::prelude::*;

// The units of the drawings: left, top, width and height. Those of the finger and the blades begin at the hinge.
const PALM: [f32; 4] = [114.0, 381.0, 874.0, 727.0];
const FINGER: [f32; 4] = [-118.5, -444.2, 674.0, 603.0];
const HINGE: [f32; 2] = [326.5, 668.2];
const WHOLE: [f32; 2] = [1010.0, 1114.0];

const PALM_ART: Art = [
    include_bytes!("claw/palm.svg"),
    include_bytes!("claw/palm_dark.svg"),
];
const FINGER_ART: Art = [
    include_bytes!("claw/finger.svg"),
    include_bytes!("claw/finger_dark.svg"),
];
const BLADE_ART: Art = [
    include_bytes!("claw/blade.svg"),
    include_bytes!("claw/blade_dark.svg"),
];

const BLADES: u32 = 20;
const BETWEEN_BLADES: f32 = 3.2 / 180.0 * PI;
const WIDE_OPEN: f32 = 64.0 / 180.0 * PI;
const OPENING: (f32, Curve) = (0.2, Curve::EASE_OUT);
const SHUTTING: (f32, Curve) = (0.08, Curve::EASE_IN);
const KICK: Spring = Spring::new(5.4, 0.3);
const KICK_SPEED: f32 = 2.0;

type Art = [&'static [u8]; 2];

#[derive(Clone, Copy)]
pub(crate) struct Claw {
    angle: Signal<f32>,
    kick: Signal<f32>,
}

impl Claw {
    pub(crate) fn new() -> Self {
        Self {
            angle: signal(0.0),
            kick: signal(0.0),
        }
    }

    pub(crate) fn snap(self) {
        let kick = move || spring_from(self.kick, 0.0, KICK_SPEED, KICK);
        let shut = move || {
            animate(self.angle, 0.0, SHUTTING).then(kick);
        };
        animate(self.angle, WIDE_OPEN, OPENING).then(shut);
    }

    pub(crate) fn drawing(self, width: f32) -> Element {
        let unit = width / WHOLE[0];
        let hinged = |art, turn: Element| {
            turn.absolute()
                .left(HINGE[0] * unit)
                .top(HINGE[1] * unit)
                .child(piece(FINGER, art, unit))
        };
        let blade = |number: u32| {
            let angle = BETWEEN_BLADES * number as f32;
            let light = 1.0 - 0.88 * number as f32 / BLADES as f32;
            let is_left_behind = move || self.angle.get() <= angle;
            let opacity = move || if is_left_behind() { light } else { 0.0 };
            hinged(BLADE_ART, row().rotation(-angle).opacity(opacity))
        };
        let finger = row().rotation(move || -self.angle.get());
        row()
            .size(width, WHOLE[1] * unit)
            .scale(move || 1.0 + self.kick.get())
            .accessibility_hidden()
            .children((1..=BLADES).rev().map(blade))
            .child(hinged(FINGER_ART, finger))
            .child(piece(PALM, PALM_ART, unit))
    }
}

fn piece([left, top, width, height]: [f32; 4], [light, dark]: Art, unit: f32) -> Element {
    let source = move || match appearance() {
        Appearance::Light => ImageSource::Static(light),
        Appearance::Dark => ImageSource::Static(dark),
    };
    image(source)
        .absolute()
        .left(left * unit)
        .top(top * unit)
        .size(width * unit, height * unit)
}
