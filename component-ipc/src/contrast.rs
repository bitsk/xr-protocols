// SPDX-License-Identifier: GPL-3.0-or-later
use crate::{AetherColorScheme, AetherUniformBlock};

pub fn luminance(rgb: [f32; 3]) -> f64 {
    let [r, g, b] = rgb.map(|linear| {
        let x = f64::from(linear);
        let srgb = if x <= 0.0031308 {
            12.92 * x
        } else {
            1.055 * x.powf(1.0 / 2.4) - 0.055
        };
        srgb.powf(2.4)
    });
    0.2126729 * r + 0.7151522 * g + 0.0721750 * b
}
/// Signed APCA 0.0.98G (SA98G); negative values mean light text on a dark surface.
pub fn apca(text: f64, background: f64) -> f64 {
    let soften = |y: f64| y + (0.022 - y).max(0.0).powf(1.414);
    let (t, b) = (soften(text), soften(background));
    if (t - b).abs() < 0.0005 {
        return 0.0;
    }
    if b > t {
        let s = 1.14 * (b.powf(0.56) - t.powf(0.57));
        if s < 0.1 { 0.0 } else { 100.0 * (s - 0.027) }
    } else {
        let s = 1.14 * (b.powf(0.65) - t.powf(0.62));
        if s > -0.1 { 0.0 } else { 100.0 * (s + 0.027) }
    }
}

/// The extrema of the linear RGB sky envelope bound all sampled directions
/// and interpolation between stops. Readability must keep one polarity.
pub fn generated_scheme(block: &AetherUniformBlock) -> Option<AetherColorScheme> {
    let tint = block.glass;
    let bound = |extremum: fn(f32, f32) -> f32| {
        luminance(std::array::from_fn(|i| {
            let sky = extremum(extremum(block.sky[0][i], block.sky[1][i]), block.sky[2][i]);
            tint[i] * tint[3] + sky * (1. - tint[3])
        }))
    };
    let low = bound(f32::min);
    let high = bound(f32::max);
    let color = |[r, g, b, _]: [f32; 4]| luminance([r, g, b]);
    let text = color(block.foreground);
    let accent = color(block.accent);
    if apca(accent, low).max(-apca(accent, high)) < 75. {
        return None;
    }
    if apca(text, low) >= 75. {
        Some(AetherColorScheme::Light)
    } else if apca(text, high) <= -75. {
        Some(AetherColorScheme::Dark)
    } else {
        None
    }
}
