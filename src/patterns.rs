//! What the lights look like at any moment, for the picture of the devices.
//!
//! The devices run their effects on their own and never say where they are, so these only look alike:
//! same colours and kind of movement, not the same moment. The keyboard's follow pictures taken of
//! the real lights on 2026-12-13.

use std::f32::consts::TAU;

use eframe::egui::{Pos2, Rgba, ecolor::Hsva, pos2};

use crate::light::{BRIGHTEST, Effect, Light};
use crate::v87::{Lighting, STATIC};

/// The keyboard's keys: left edge, top edge and width, measured in keys.
pub const KEYS: [(f32, f32, f32); 88] = [
    (0.1, 0.0, 1.0),
    (1.7, 0.0, 1.0),
    (2.8, 0.0, 1.0),
    (3.9, 0.0, 1.0),
    (5.0, 0.0, 1.0),
    (6.6, 0.0, 1.0),
    (7.7, 0.0, 1.0),
    (8.8, 0.0, 1.0),
    (9.9, 0.0, 1.0),
    (11.5, 0.0, 1.0),
    (12.6, 0.0, 1.0),
    (13.7, 0.0, 1.0),
    (14.8, 0.0, 1.0),
    (16.3, 0.0, 1.0),
    (17.9, 0.0, 1.0),
    (19.0, 0.0, 1.0),
    (20.1, 0.0, 1.0),
    (0.1, 1.25, 1.0),
    (1.2, 1.25, 1.0),
    (2.3, 1.25, 1.0),
    (3.4, 1.25, 1.0),
    (4.5, 1.25, 1.0),
    (5.6, 1.25, 1.0),
    (6.7, 1.25, 1.0),
    (7.8, 1.25, 1.0),
    (8.9, 1.25, 1.0),
    (10.0, 1.25, 1.0),
    (11.1, 1.25, 1.0),
    (12.2, 1.25, 1.0),
    (13.3, 1.25, 1.0),
    (14.5, 1.25, 2.8),
    (17.9, 1.25, 1.0),
    (19.0, 1.25, 1.0),
    (20.1, 1.25, 1.0),
    (0.1, 2.4, 1.8),
    (2.0, 2.4, 1.0),
    (3.1, 2.4, 1.0),
    (4.2, 2.4, 1.0),
    (5.3, 2.4, 1.0),
    (6.4, 2.4, 1.0),
    (7.5, 2.4, 1.0),
    (8.6, 2.4, 1.0),
    (9.7, 2.4, 1.0),
    (10.8, 2.4, 1.0),
    (11.9, 2.4, 1.0),
    (13.0, 2.4, 1.0),
    (14.1, 2.4, 1.0),
    (15.2, 2.4, 2.1),
    (17.9, 2.4, 1.0),
    (19.0, 2.4, 1.0),
    (20.1, 2.4, 1.0),
    (0.1, 3.55, 2.25),
    (2.45, 3.55, 1.0),
    (3.55, 3.55, 1.0),
    (4.65, 3.55, 1.0),
    (5.75, 3.55, 1.0),
    (6.85, 3.55, 1.0),
    (7.95, 3.55, 1.0),
    (9.05, 3.55, 1.0),
    (10.15, 3.55, 1.0),
    (11.25, 3.55, 1.0),
    (12.35, 3.55, 1.0),
    (13.45, 3.55, 1.0),
    (14.55, 3.55, 2.75),
    (0.1, 4.7, 3.0),
    (3.2, 4.7, 1.0),
    (4.3, 4.7, 1.0),
    (5.4, 4.7, 1.0),
    (6.5, 4.7, 1.0),
    (7.6, 4.7, 1.0),
    (8.7, 4.7, 1.0),
    (9.8, 4.7, 1.0),
    (10.9, 4.7, 1.0),
    (12.0, 4.7, 1.0),
    (13.1, 4.7, 1.0),
    (14.2, 4.7, 3.1),
    (19.0, 4.7, 1.0),
    (0.1, 5.85, 1.5),
    (1.7, 5.85, 1.5),
    (3.3, 5.85, 1.5),
    (4.9, 5.85, 6.0),
    (11.0, 5.85, 1.5),
    (12.6, 5.85, 1.5),
    (14.2, 5.85, 1.5),
    (15.8, 5.85, 1.5),
    (17.9, 5.85, 1.0),
    (19.0, 5.85, 1.0),
    (20.1, 5.85, 1.0),
];
/// The area the keys cover.
pub const KEYS_WIDE: f32 = 21.2;
pub const KEYS_HIGH: f32 = 6.85;

/// The picture presses a key this often, for the effects that answer to key presses.
const PRESS: f64 = 0.9;
/// No key press shows for longer than this, at full pace.
const FADED: f64 = 2.5;
/// This effect stays as it is until a key is pressed, which the picture leaves out.
const TRIGGER: u8 = 17;

/// Light adds up: these colours have no opacity, so painting one brightens what is below.
pub const DARK: Rgba = Rgba::TRANSPARENT;

/// `hue` goes round once from 0 to 1.
fn pure(hue: f32) -> Rgba {
    let colour = Rgba::from(Hsva::new(hue.rem_euclid(1.0), 1.0, 1.0, 1.0));
    Rgba::from_rgba_premultiplied(colour.r(), colour.g(), colour.b(), 0.0)
}

/// How far `time` is into a repeating `period`, from 0 to 1.
fn turn(time: f64, period: f64) -> f32 {
    (time / period).rem_euclid(1.0) as f32
}

/// There and back again, from 0 to 1.
fn swing(turn: f32) -> f32 {
    1.0 - (turn * 2.0 - 1.0).abs()
}

fn breath(turn: f32) -> f32 {
    0.5 - 0.5 * (turn * TAU).cos()
}

/// 1 at no distance, falling to 0 at `reach`.
fn near(distance: f32, reach: f32) -> f32 {
    (1.0 - distance.abs() / reach).max(0.0)
}

/// A number from 0 to 1 that looks random but is always the same for the same input.
fn scatter(a: u64, b: u64) -> f32 {
    let mut x = a.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ b.wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((x ^ (x >> 31)) >> 40) as f32 / (1u64 << 24) as f32
}

/// Whether the light changes by itself.
pub fn moves(light: &Light) -> bool {
    light.on && light.effect != Effect::Steady
}

/// Light `i` of the `count` lights of a device that takes colours directly.
pub fn led(light: &Light, i: usize, count: usize, time: f64) -> Rgba {
    if !light.on {
        return DARK;
    }
    let time = time * [0.5, 1.0, 2.0][usize::from(light.speed.min(2))];
    let [r, g, b] = light.rgb().map(|c| f32::from(c) / 255.0);
    let colour = Rgba::from_rgba_premultiplied(r, g, b, 0.0);
    let n = count as f32;
    let at = i as f32;
    // How far this light is behind something that circles past all of them.
    let behind = |head: f32| (head * n - at).rem_euclid(n);
    let shown = match light.effect {
        Effect::Steady => colour,
        Effect::Breathing => colour * breath(turn(time, 4.0)),
        Effect::Flashing => colour * on_if(turn(time, 1.2) < 0.5),
        Effect::DoubleFlash => {
            let t = turn(time, 1.6);
            colour * on_if(t < 0.12 || (0.24..0.36).contains(&t))
        }
        Effect::Lightning => {
            let strike = (time / 1.3) as u64;
            let t = turn(time, 1.3) - scatter(strike, 1) * 0.5;
            let flicker = on_if((t * 22.0).rem_euclid(1.0) < 0.6);
            colour * (near(t, 0.4) * flicker * on_if(t >= 0.0))
        }
        Effect::Meteor => {
            let tail = near(behind(turn(time, 1.5)), n * 0.7);
            colour * (tail * tail)
        }
        Effect::Planets => {
            [(0.0, 3.0), (0.33, -4.2), (0.6, 5.5)]
                .into_iter()
                .fold(DARK, |sum, (hue, period)| {
                    let apart = behind(turn(time, period) + hue);
                    sum + pure(hue) * near(apart.min(n - apart), 1.4)
                })
        }
        Effect::Wave => colour * breath(at / n - turn(time, 2.0)),
        Effect::Marquee => colour * on_if((i + (time * 3.0) as usize).is_multiple_of(2)),
        Effect::Rainbow => pure(turn(time, 6.0)),
        Effect::RainbowWave => pure(at / n + turn(time, 3.0)),
        Effect::Visor => colour * near(swing(turn(time, 2.4)) * (n - 1.0) - at, 1.6),
        Effect::RainbowFlash => {
            let flash = (time / 1.2).floor();
            pure(turn(flash, 7.0)) * on_if(turn(time, 1.2) < 0.5)
        }
        Effect::Stack => {
            // One after the other runs in from the start, and they pile up at the end.
            let mut step = (time * 8.0) as usize % (count * (count + 1) / 2 + count);
            let mut piled = 0;
            while piled < count && step >= count - piled {
                step -= count - piled;
                piled += 1;
            }
            colour * on_if(i >= count - piled || (i == step && piled < count))
        }
    };
    shown * (f32::from(light.brightness) / f32::from(BRIGHTEST)).min(1.0)
}

fn on_if(lit: bool) -> f32 {
    if lit { 1.0 } else { 0.0 }
}

/// Whether the keyboard's lights change by themselves, or with the key presses in the picture.
pub fn keys_move(lighting: &Lighting) -> bool {
    lighting.on && lighting.solid.is_none() && ![STATIC, TRIGGER].contains(&lighting.effect)
}

pub fn middle(key: usize) -> Pos2 {
    let (x, y, width) = KEYS[key];
    pos2(x + width / 2.0, y + 0.5)
}

/// The light around one key.
pub fn key(lighting: &Lighting, key: usize, time: f64) -> Rgba {
    if !lighting.on {
        return DARK;
    }
    let bright = f32::from(lighting.brightness) / 255.0;
    if let Some(hue) = lighting.solid {
        return pure(f32::from(hue) / 360.0) * bright;
    }
    let pace = [0.25, 0.5, 0.75, 1.0][usize::from(lighting.speed.min(3))];
    let t = time * pace;
    let at = middle(key);
    let (x, y) = (at.x, at.y);
    let centre = at - pos2(KEYS_WIDE / 2.0, KEYS_HIGH / 2.0);
    let red = pure(0.0);
    let cyan = Rgba::from_rgba_premultiplied(0.25, 0.9, 1.0, 0.0);

    let shown = match lighting.effect {
        // Wave
        1 => pure(x / 16.0 - turn(t, 2.5)),
        // Colour cloud
        2 => {
            let drift = (t % 1000.0) as f32;
            let cloud = (x * 0.35 + drift * 0.9).sin() + (y * 0.8 - drift * 0.7).sin();
            pure(0.2 * cloud + turn(t, 9.0))
        }
        // Vortex
        3 => pure(centre.y.atan2(centre.x) / TAU + turn(t, 2.5)),
        // Mixed colours, the one that also makes the solid colours
        4 => pure(-turn(t, 5.75)),
        // Breathing
        5 => red * breath(turn(t, 2.5)),
        STATIC => red,
        // Slowly off
        7 => answer(t, pace, |pressed, _, age| {
            cyan * (on_if(pressed == key) * near(age, 2.5))
        }),
        // Stone
        8 => answer(t, pace, |_, from, age| {
            let front = age * 9.0;
            cyan * (near(from.distance(at) - front, 1.5) * near(age, 2.0))
        }),
        // Laser
        9 => answer(t, pace, |_, from, age| {
            let front = age * 16.0;
            let same_row = on_if((from.y - y).abs() < 0.5);
            cyan * (same_row * near((from.x - x).abs() - front, 2.5))
        }),
        // Starry
        10 => {
            let shifted = t / 1.4 + f64::from(scatter(key as u64, 0));
            let lit = on_if(scatter(key as u64, shifted as u64 + 1) < 0.4);
            pure(0.95) * (lit * swing(turn(shifted, 1.0)))
        }
        // Flowers
        11 => pure(2.0 * centre.y.atan2(centre.x) / TAU + centre.length() / 11.0 - turn(t, 2.5)),
        // Traverse
        12 => pure(y / KEYS_HIGH - turn(t, 3.0)),
        // Wave bar
        13 => red * near(turn(t, 2.2) * (KEYS_WIDE + 8.0) - 4.0 - x, 4.0),
        // Meteor
        14 => (0..4u32).fold(DARK, |sum, meteor| {
            let shifted = t / 1.4 + f64::from(meteor) / 4.0;
            let start = scatter(shifted as u64, meteor.into()) * (KEYS_WIDE + 5.0);
            let fallen = turn(shifted, 1.0) * 16.0 - 2.0;
            // It falls to the left, with its tail behind it.
            let behind = fallen - y;
            let off = (start - y) - x;
            sum + red * (near(off, 0.9) * near(behind, 5.0) * on_if(behind >= 0.0))
        }),
        // Rain
        15 => {
            let column = x.round() as u64;
            let shifted = t / 1.3 + f64::from(scatter(column, 7));
            let drop = turn(shifted, 1.0) * 13.0 - 1.0;
            let wet = on_if(scatter(column, shifted as u64) < 0.65);
            red * (wet * near(drop - y, 3.5) * on_if(drop >= y))
        }
        // Scan
        16 => red * near(swing(turn(t, 3.0)) * KEYS_WIDE - x, 2.4),
        TRIGGER => pure(0.86),
        // Centre spread
        18 => pure(centre.length() / 11.0 - turn(t, 2.5)),
        // Centre two
        19 => {
            let side = KEYS_WIDE / 4.0;
            pure((centre.x.abs() - side).hypot(centre.y) / 9.0 - turn(t, 2.5))
        }
        // Thunder and thunder run: bands of colour with a jagged edge
        20 => pure((x + jag(y)) / 34.0 - turn(t, 6.0)),
        21 => pure((x + jag(y)) / 22.0 - turn(t, 2.5)),
        // Water drop
        22 => answer(t, pace, |_, from, age| {
            cyan * (near(from.distance(at) - age * 6.0, 1.2) * near(age, 1.4))
        }),
        // Water loop
        23 => answer(t, pace, |_, from, age| {
            let ripples = [0.0, 3.0].map(|late| near(from.distance(at) - age * 8.0 + late, 1.1));
            cyan * (ripples[0].max(ripples[1]) * near(age, 2.2))
        }),
        // Cross
        24 => answer(t, pace, |_, from, age| {
            let lined_up = (from.y - y).abs() < 0.5 || (from.x - x).abs() < 0.55;
            cyan * (on_if(lined_up) * near(age, 1.2))
        }),
        _ => DARK,
    };
    shown * bright
}

fn jag(y: f32) -> f32 {
    (y * 0.45).rem_euclid(2.0) * 3.0
}

/// The light that the last few key presses in the picture leave behind. `light` gets the pressed
/// key, its middle and how long ago it was pressed. `time` runs at the pace of the effect.
fn answer(time: f64, pace: f64, light: impl Fn(usize, Pos2, f32) -> Rgba) -> Rgba {
    let every = PRESS * pace;
    let last = (time / every) as u64;
    let first = last.saturating_sub((FADED / every) as u64 + 1);
    (first..=last).fold(DARK, |sum, press| {
        let pressed = (scatter(press, 3) * KEYS.len() as f32) as usize;
        let age = (time - press as f64 * every) as f32;
        sum + light(pressed, middle(pressed), age)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::msi;
    use crate::v87::EFFECTS;

    fn times() -> impl Iterator<Item = f64> {
        (0..400).map(|i| f64::from(i) * 0.05)
    }

    #[test]
    fn every_effect_lights_up_and_only_the_moving_ones_move() {
        for effect in msi::EFFECTS {
            for hue in [None, Some(120)] {
                let light = Light {
                    effect,
                    hue,
                    ..Default::default()
                };
                let frames: Vec<Vec<Rgba>> = times()
                    .map(|t| (0..8).map(|i| led(&light, i, 8, t)).collect())
                    .collect();
                let name = effect.name();
                let lit = frames.iter().flatten().any(|c| c.intensity() > 0.1);
                assert!(lit, "{name} never lights up");
                let changes = frames.iter().any(|f| *f != frames[0]);
                assert_eq!(changes, moves(&light), "{name}");
            }
        }
        for (effect, name) in EFFECTS {
            let lighting = Lighting {
                on: true,
                effect,
                solid: None,
                brightness: 255,
                speed: 2,
            };
            let frames: Vec<Vec<Rgba>> = times()
                .map(|t| (0..KEYS.len()).map(|k| key(&lighting, k, t)).collect())
                .collect();
            let lit = frames.iter().flatten().any(|c| c.intensity() > 0.1);
            assert!(lit, "{name} never lights up");
            let changes = frames.iter().any(|f| *f != frames[0]);
            assert_eq!(changes, keys_move(&lighting), "{name}");
        }
    }

    #[test]
    fn lights_that_are_off_stay_dark() {
        let light = Light {
            on: false,
            effect: Effect::Rainbow,
            ..Default::default()
        };
        assert_eq!(led(&light, 0, 8, 1.0), DARK);
        let lighting = Lighting {
            on: false,
            solid: Some(180),
            ..Default::default()
        };
        assert_eq!(key(&lighting, 0, 1.0), DARK);
    }

    #[test]
    fn colour_and_brightness_are_the_chosen_ones() {
        let light = Light {
            hue: Some(120),
            brightness: 5,
            ..Default::default()
        };
        assert_eq!(led(&light, 3, 8, 9.0).to_array(), [0.0, 0.5, 0.0, 0.0]);
        let lighting = Lighting {
            on: true,
            solid: Some(240),
            brightness: 255,
            ..Default::default()
        };
        let [r, g, b, _] = key(&lighting, 40, 9.0).to_array();
        assert!(r < 1e-5 && g < 1e-5 && b > 0.999, "{r} {g} {b}");
    }

    #[test]
    fn keys_do_not_overlap() {
        for (i, a) in KEYS.iter().enumerate() {
            assert!(a.0 + a.2 <= KEYS_WIDE && a.1 + 1.0 <= KEYS_HIGH + 0.01);
            for b in &KEYS[i + 1..] {
                let apart = a.1 + 1.0 <= b.1 || a.0 + a.2 <= b.0 || b.0 + b.2 <= a.0;
                assert!(apart, "{a:?} {b:?}");
            }
        }
    }
}
