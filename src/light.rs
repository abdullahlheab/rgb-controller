//! What the fans, the motherboard, the graphics card and the monitor can show. Unlike the keyboard, their
//! controllers take any colour directly.

use eframe::egui::{Rgba, ecolor::Hsva};

/// Brightness goes in tenths, because the motherboard has no finer steps.
pub const BRIGHTEST: u8 = 10;
pub const FASTEST: u8 = 2;

/// The numbers are the motherboard's own. Only effects that were seen working on the real lights
/// are listed.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[repr(u8)]
pub enum Effect {
    Steady = 1,
    Breathing = 2,
    Flashing = 3,
    DoubleFlash = 4,
    Lightning = 5,
    Meteor = 7,
    Planets = 16,
    Wave = 23,
    Marquee = 24,
    Rainbow = 25,
    RainbowWave = 26,
    Visor = 27,
    RainbowFlash = 29,
    Stack = 36,
}

impl Effect {
    pub fn name(self) -> &'static str {
        match self {
            Self::Steady => "Steady",
            Self::Breathing => "Breathing",
            Self::Flashing => "Flashing",
            Self::DoubleFlash => "Double flash",
            Self::Lightning => "Lightning",
            Self::Meteor => "Meteor",
            Self::Planets => "Planets",
            Self::Wave => "Wave",
            Self::Marquee => "Marquee",
            Self::Rainbow => "Rainbow",
            Self::RainbowWave => "Rainbow wave",
            Self::Visor => "Visor",
            Self::RainbowFlash => "Rainbow flash",
            Self::Stack => "Stack",
        }
    }

    /// The others bring their own colours.
    pub fn takes_colour(self) -> bool {
        !matches!(
            self,
            Self::Planets | Self::Rainbow | Self::RainbowWave | Self::RainbowFlash
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Light {
    pub on: bool,
    pub effect: Effect,
    /// In degrees. `None` is white.
    pub hue: Option<u16>,
    pub brightness: u8,
    pub speed: u8,
}

impl Default for Light {
    fn default() -> Self {
        Self {
            on: true,
            effect: Effect::Steady,
            hue: None,
            brightness: BRIGHTEST,
            speed: 1,
        }
    }
}

impl Light {
    /// LEDs are linear, so these are not the numbers a screen needs for the same colour.
    pub fn rgb(&self) -> [u8; 3] {
        let saturation = if self.hue.is_some() { 1.0 } else { 0.0 };
        let hue = f32::from(self.hue.unwrap_or(0)) / 360.0;
        let [r, g, b, _] = Rgba::from(Hsva::new(hue, saturation, 1.0, 1.0)).to_array();
        [r, g, b].map(|c| (c * 255.0).round() as u8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hues_become_led_colours() {
        let rgb = |hue| {
            Light {
                hue,
                ..Default::default()
            }
            .rgb()
        };
        assert_eq!(rgb(None), [255, 255, 255]);
        assert_eq!(rgb(Some(0)), [255, 0, 0]);
        assert_eq!(rgb(Some(30)), [255, 128, 0]);
        assert_eq!(rgb(Some(240)), [0, 0, 255]);
    }
}
