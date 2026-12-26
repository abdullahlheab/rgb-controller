//! MSI MAG B550 Tomahawk lights ("Mystic Light"): the lights on the board itself and everything on
//! its light headers. The case fans hang on one of those headers, they have no USB of their own.
//!
//! One 185-byte feature report holds the whole state: a block of settings per light zone and, last,
//! a flag that stores it all in the board's flash. That flag stays 0: flash wears out, and the app
//! puts the lights back when it starts. The layout comes from the OpenRGB project and was checked
//! against this board with a camera on 2026-12-14.

use crate::hid::Device;
use crate::light::{BRIGHTEST, Effect, FASTEST, Light};

const ID: &str = "vid_1462&pid_7c91";
const PRODUCT: &str = "MYSTIC LIGHT";

const REPORT: u8 = 0x52;
const SIZE: usize = 185;
const STORE: usize = 184;
type State = [u8; SIZE];

/// Both front fans share JRAINBOW1 and get the same signal, so they can't differ. JRAINBOW2 is empty
/// and gets the same, for a fan plugged in there.
const FANS: [usize; 2] = [31, 42];
const LIGHTS_ON_BOARD: usize = 74;
/// JRGB1 and JRGB2, for plain light strips. Both are empty and follow the lights on the board.
const STRIPS: [usize; 2] = [1, 174];

/// How many LEDs a moving effect runs along. The fans have 8 and all show the same; with the
/// factory setting of 100, a meteor spends most of its time beyond them, in the dark.
const FAN_LEDS: u8 = 8;

const OWN_COLOUR: u8 = 0x80;
const ONBOARD: u8 = 0x01;

pub const EFFECTS: [Effect; 14] = [
    Effect::Steady,
    Effect::Breathing,
    Effect::Flashing,
    Effect::DoubleFlash,
    Effect::Lightning,
    Effect::Meteor,
    Effect::Wave,
    Effect::Marquee,
    Effect::Visor,
    Effect::Stack,
    Effect::Rainbow,
    Effect::RainbowWave,
    Effect::RainbowFlash,
    Effect::Planets,
];

pub fn locate(paths: &[String]) -> Option<&String> {
    paths.iter().find(|p| p.contains(ID))
}

pub struct Board(Device);

impl Board {
    pub fn open(path: &str) -> Result<Self, String> {
        let device = Device::open(path)?;
        match device.product()? {
            p if p == PRODUCT => Ok(Self(device)),
            p => Err(format!("this is a different controller ({p})")),
        }
    }

    /// Leaves lights that are `None` as they are.
    pub fn apply(&self, fans: Option<&Light>, board: Option<&Light>) -> Result<(), String> {
        let mut state = [0; SIZE];
        state[0] = REPORT;
        self.0.get_feature(&mut state)?;
        // Byte 1 is the effect of a zone that always has one, so 0 means an empty answer.
        if state[0] != REPORT || state[1] == 0 {
            return Err("the motherboard sent an unexpected answer".into());
        }
        change(&mut state, fans, board);
        self.0.set_feature(&state)
    }
}

fn change(state: &mut State, fans: Option<&Light>, board: Option<&Light>) {
    if let Some(light) = fans {
        for zone in FANS {
            state[zone..][..9].copy_from_slice(&block(light, OWN_COLOUR));
            state[zone + 10] = FAN_LEDS;
        }
    }
    if let Some(light) = board {
        state[LIGHTS_ON_BOARD..][..9].copy_from_slice(&block(light, OWN_COLOUR | ONBOARD));
        for zone in STRIPS {
            state[zone..][..9].copy_from_slice(&block(light, OWN_COLOUR));
        }
    }
    state[STORE] = 0;
}

/// Effect, colour, speed and brightness, second colour, flags.
fn block(light: &Light, flags: u8) -> [u8; 9] {
    let (effect, [r, g, b]) = if light.on {
        (light.effect, light.rgb())
    } else {
        (Effect::Steady, [0; 3])
    };
    let pace = light.speed.min(FASTEST) | light.brightness.min(BRIGHTEST) << 2;
    [effect as u8, r, g, b, pace, 0, 0, 0, flags]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hid;

    #[test]
    fn only_the_wanted_lights_change_and_nothing_is_stored() {
        let before = [0xEE; SIZE];
        let blue = Light {
            effect: Effect::Meteor,
            hue: Some(240),
            brightness: 5,
            speed: 2,
            ..Default::default()
        };

        let mut state = before;
        change(&mut state, Some(&blue), None);
        let fan = [7, 0, 0, 255, 0b10110, 0, 0, 0, 0x80, 0xEE, 8];
        let mut expected = before;
        expected[31..42].copy_from_slice(&fan);
        expected[42..53].copy_from_slice(&fan);
        expected[184] = 0;
        assert_eq!(state, expected);

        let mut state = before;
        change(&mut state, None, Some(&blue));
        let mut expected = before;
        expected[74..83].copy_from_slice(&[7, 0, 0, 255, 0b10110, 0, 0, 0, 0x81]);
        expected[1..10].copy_from_slice(&fan[..9]);
        expected[174..183].copy_from_slice(&fan[..9]);
        expected[184] = 0;
        assert_eq!(state, expected);
    }

    #[test]
    fn off_is_steady_black() {
        let off = Light {
            on: false,
            effect: Effect::Rainbow,
            ..Default::default()
        };
        assert_eq!(block(&off, OWN_COLOUR)[..4], [1, 0, 0, 0]);
    }

    /// Needs the real motherboard: `cargo test -- --ignored`
    #[test]
    #[ignore]
    fn real_board_accepts_its_own_state() {
        let paths = hid::paths();
        let board = Board::open(locate(&paths).expect("no MSI board")).unwrap();
        board.apply(None, None).unwrap();
    }
}
