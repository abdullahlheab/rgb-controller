//! ASUS ROG Strix XG27AQDMG: the three lights on the back of the monitor ("Aura").
//!
//! The messages come from the OpenRGB project, the effect numbers from its code for ASUS motherboards.
//! Both were checked on this monitor with a camera on 2026-12-14. Nothing here is stored: after the
//! monitor was off, it shows what its own menu says until the app sends the lights again.

use crate::hid::Device;
use crate::light::{BRIGHTEST, Effect, Light};

const ID: &str = "vid_0b05&pid_1ba3&mi_01";
const PRODUCT: &str = "ROG Gaming Display Aura Device";

const REPORT: u8 = 0xEC;
const SET_EFFECT: u8 = 0x35;
const SET_COLOUR: u8 = 0x36;
const ALL_LIGHTS: u8 = 0b111;
type Message = [u8; 65];

/// They have one speed, and those with their own colours also one brightness.
pub const EFFECTS: [Effect; 5] = [
    Effect::Steady,
    Effect::Breathing,
    Effect::Flashing,
    Effect::Rainbow,
    Effect::RainbowWave,
];

pub fn locate(paths: &[String]) -> Option<&String> {
    paths.iter().find(|p| p.contains(ID))
}

pub struct Monitor(Device);

impl Monitor {
    pub fn open(path: &str) -> Result<Self, String> {
        let device = Device::open(path)?;
        match device.product()? {
            p if p == PRODUCT => Ok(Self(device)),
            p => Err(format!("this is a different device ({p})")),
        }
    }

    pub fn apply(&self, light: &Light) -> Result<(), String> {
        messages(light)
            .iter()
            .try_for_each(|m| self.0.write(m, 500))
    }
}

fn messages(light: &Light) -> [Message; 2] {
    let number = match light.effect {
        _ if !light.on => 1,
        Effect::Breathing => 2,
        Effect::Flashing => 3,
        Effect::Rainbow => 4,
        Effect::RainbowWave => 5,
        _ => 1,
    };
    let brightness = if light.on {
        light.brightness.min(BRIGHTEST)
    } else {
        0
    };
    let rgb = light
        .rgb()
        .map(|c| (u16::from(c) * u16::from(brightness) / u16::from(BRIGHTEST)) as u8);

    let mut effect = [0; 65];
    effect[..9].copy_from_slice(&[REPORT, SET_EFFECT, 0, 0, 0, number, 0, 0, 1]);
    let mut colour = [0; 65];
    colour[..5].copy_from_slice(&[REPORT, SET_COLOUR, 0, ALL_LIGHTS, 0]);
    colour[5..14].copy_from_slice(&[rgb; 3].concat());
    [effect, colour]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hid;

    fn start(light: &Light) -> [Vec<u8>; 2] {
        messages(light).map(|m| m[..15].to_vec())
    }

    #[test]
    fn messages_match_those_tried_on_the_monitor() {
        let mut light = Light {
            effect: Effect::Breathing,
            hue: Some(240),
            brightness: 5,
            ..Default::default()
        };
        assert_eq!(
            start(&light),
            [
                [0xEC, 0x35, 0, 0, 0, 2, 0, 0, 1, 0, 0, 0, 0, 0, 0],
                [0xEC, 0x36, 0, 7, 0, 0, 0, 127, 0, 0, 127, 0, 0, 127, 0],
            ]
        );
        light.on = false;
        assert_eq!(
            start(&light),
            [
                [0xEC, 0x35, 0, 0, 0, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0],
                [0xEC, 0x36, 0, 7, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            ]
        );
    }

    /// Needs the real monitor, and turns its lights off: `cargo test -- --ignored`
    #[test]
    #[ignore]
    fn real_monitor_accepts_a_light() {
        let paths = hid::paths();
        let monitor = Monitor::open(locate(&paths).expect("no ASUS monitor")).unwrap();
        let off = Light {
            on: false,
            ..Default::default()
        };
        monitor.apply(&off).unwrap();
    }
}
