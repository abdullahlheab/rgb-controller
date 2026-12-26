//! CIDOO V87 over the cable or its 2.4 GHz receiver, using the VIA protocol (version 9) on usage page
//! FF60. Both take the same commands, and the lights do the same at the same pace.
//!
//! The firmware acknowledges lighting changes but always reads back the same values, so this
//! driver remembers what it sent instead of asking the keyboard.
//!
//! Solid colours need a trick. The firmware acknowledges VIA's colour command (0x83) and ignores it,
//! but the "Mixed colours" effect shows one colour on every key and moves it once round the colour
//! wheel, always at the same pace and always starting from red. A speed above the real maximum stops
//! the animation where it is. So a colour is shown by starting that effect and stopping it at the
//! right moment. All of this was measured on the real lights with a camera on 2026-12-13.
//!
//! After five minutes without a key press a wireless keyboard goes dark and stops answering until the
//! next one, and it misses whatever was sent in between.
//!
//! Never write to interface 2 of either device. Related boards take firmware updates there, and their
//! receivers turn such writes into key presses.

use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::hid::Device;

const WIRED: &str = "vid_320f&pid_5055&mi_01"; // mi_01 is the VIA interface
const WIRELESS: &str = "vid_320f&pid_5088&mi_01";
/// Other EVision boards share these IDs, so the product name has to match as well.
const PRODUCTS: [&str; 2] = ["CIDOO V87", "Wireless Gaming Keyboard"];

/// Answers take 30 ms over the receiver, and up to 90 ms now and then.
const PATIENCE_MS: u32 = 500;
const GLANCE_MS: u32 = 150;

const PROTOCOL_VERSION: u8 = 0x01;
const SET: u8 = 0x07;
const SAVE: u8 = 0x09;
const UNHANDLED: u8 = 0xFF;

const BRIGHTNESS: u8 = 0x80;
const EFFECT: u8 = 0x81;
const SPEED: u8 = 0x82;

const OFF: u8 = 0;
pub const STATIC: u8 = 6;
pub const MAX_SPEED: u8 = 3;

/// "Mixed colours", the effect behind the solid colours.
const WHEEL: u8 = 4;
/// Any speed just above the maximum stops the animation. While stopped, the keyboard also ignores
/// changes of effect and brightness, so a normal speed has to be sent first.
const STOPPED: u8 = MAX_SPEED + 1;
/// One trip round the colour wheel at `MAX_SPEED`.
const LAP: Duration = Duration::from_millis(5750);
/// Where on that trip each hue shows up. Evenly spaced hues would look too blue around cyan.
const STOPS: [(u16, u16); 11] = [
    (0, 5750),
    (30, 5080),
    (60, 4750),
    (120, 3900),
    (180, 3120),
    (210, 2640),
    (240, 1920),
    (275, 1250),
    (300, 880),
    (330, 560),
    (360, 100), // any earlier and the lights may still be off after the restart
];
/// How long the lights stay off so that the effect starts from red again.
const RESTART: Duration = Duration::from_millis(150);
/// A new brightness shows only once the animation takes a step. At the lowest speed that takes 90 ms,
/// and waiting only 100 ms still missed one change in six.
/// The colour then moves a quarter as far as it would at `MAX_SPEED`.
const NUDGE: Duration = Duration::from_millis(150);
/// Nudges add up. Closer than this to the right place, the difference can't be seen.
const CLOSE_ENOUGH: Duration = Duration::from_millis(120);

/// Firmware effect number and display name, in the order of CIDOO's own VIA file.
pub const EFFECTS: [(u8, &str); 24] = [
    (1, "Wave"),
    (2, "Colour cloud"),
    (3, "Vortex"),
    (4, "Mixed colours"),
    (5, "Breathing"),
    (STATIC, "Static"),
    (7, "Slowly off"),
    (8, "Stone"),
    (9, "Laser"),
    (10, "Starry"),
    (11, "Flowers"),
    (12, "Traverse"),
    (13, "Wave bar"),
    (14, "Meteor"),
    (15, "Rain"),
    (16, "Scan"),
    (17, "Trigger"),
    (18, "Centre spread"),
    (19, "Centre two"),
    (20, "Thunder"),
    (21, "Thunder run"),
    (22, "Water drop"),
    (23, "Water loop"),
    (24, "Cross"),
];

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Lighting {
    pub on: bool,
    pub effect: u8,
    pub brightness: u8,
    pub speed: u8,
    /// Hue in degrees of one steady colour for all keys. Takes the place of `effect`.
    pub solid: Option<u16>,
}

impl Default for Lighting {
    fn default() -> Self {
        Self {
            on: true,
            effect: STATIC,
            brightness: 255,
            speed: 2,
            solid: None,
        }
    }
}

impl Lighting {
    /// The effect goes last so it starts with its new speed and brightness, and because the
    /// keyboard ignores it while stopped on a solid colour.
    fn settings(&self) -> [(u8, u8); 3] {
        [
            (BRIGHTNESS, self.brightness),
            (SPEED, self.speed.min(MAX_SPEED)),
            (EFFECT, if self.on { self.effect } else { OFF }),
        ]
    }
}

/// How far round the colour wheel a hue is.
fn stop_for(hue: u16) -> Duration {
    // Red is both the start and the end of the trip. The start is quicker to reach.
    let hue = if hue.is_multiple_of(360) {
        360
    } else {
        hue % 360
    };
    let i = STOPS.iter().rposition(|(h, _)| *h < hue).unwrap();
    let ((h0, t0), (h1, t1)) = (STOPS[i], STOPS[i + 1]);
    let part = f64::from(hue - h0) / f64::from(h1 - h0);
    let ms = f64::from(t0) + (f64::from(t1) - f64::from(t0)) * part;
    Duration::from_secs_f64(ms / 1000.0)
}

/// The colour wheel effect while a solid colour is shown or on its way.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Wheel {
    brightness: u8,
    /// Where the colour was when it last started or stopped moving.
    position: Duration,
    moving_since: Option<Instant>,
}

impl Wheel {
    fn now(&self) -> Duration {
        let moved = self.moving_since.map_or(Duration::ZERO, |t| t.elapsed());
        let position = (self.position + moved).as_secs_f64() % LAP.as_secs_f64();
        Duration::from_secs_f64(position)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Presence {
    #[default]
    Missing,
    /// Connected by cable, with the path to open.
    Wired(String),
    /// Connected through the receiver, which is there even if the keyboard is off or asleep.
    Wireless(String),
}

pub fn locate(paths: &[String]) -> Presence {
    let find = |id: &str| paths.iter().find(|p| p.contains(id)).cloned();
    // The keyboard shows up on the cable only in wired mode, and then it doesn't hear the receiver.
    find(WIRED)
        .map(Presence::Wired)
        .or_else(|| find(WIRELESS).map(Presence::Wireless))
        .unwrap_or_default()
}

pub trait Transport {
    /// Sends one 32-byte VIA message and returns the keyboard's reply, if it comes in time.
    fn exchange(&mut self, message: &[u8], wait_ms: u32) -> Result<Option<[u8; 32]>, String>;
}

impl Transport for Device {
    fn exchange(&mut self, message: &[u8], wait_ms: u32) -> Result<Option<[u8; 32]>, String> {
        // Byte 0 of both reports is the report ID, which is 0 here.
        let mut report = [0; 33];
        // Drop replies left over from an earlier timeout or from another program.
        while self.read(&mut report, 0)? {}

        let mut out = [0; 33];
        out[1..=message.len()].copy_from_slice(message);
        self.write(&out, PATIENCE_MS)?;
        let answered = self.read(&mut report, wait_ms)?;
        Ok(answered.then(|| report[1..].try_into().unwrap()))
    }
}

pub struct V87<T> {
    link: T,
    /// The last effect settings the keyboard accepted, unless it shows a solid colour.
    sent: Option<[(u8, u8); 3]>,
    wheel: Option<Wheel>,
}

impl V87<Device> {
    pub fn open(path: &str) -> Result<Self, String> {
        let device = Device::open(path)?;
        match device.product()? {
            p if PRODUCTS.contains(&p.as_str()) => Ok(Self::new(device)),
            p => Err(format!("this is a different keyboard ({p})")),
        }
    }
}

impl<T: Transport> V87<T> {
    fn new(link: T) -> Self {
        Self {
            link,
            sent: None,
            wheel: None,
        }
    }

    /// Whether the keyboard answers. One that was believed `awake` gets more time, because taking it
    /// for asleep would send its lights again.
    pub fn answers(&mut self, awake: bool) -> Result<bool, String> {
        let wait_ms = if awake { PATIENCE_MS } else { GLANCE_MS };
        match self.link.exchange(&[PROTOCOL_VERSION], wait_ms)? {
            None => Ok(false),
            Some([PROTOCOL_VERSION, 0, 9, ..]) => Ok(true),
            Some(reply) => Err(format!("it speaks another protocol ({:x?})", &reply[..3])),
        }
    }

    fn set(&mut self, id: u8, value: u8) -> Result<(), String> {
        let reply = self.link.exchange(&[SET, id, value], PATIENCE_MS)?;
        match reply.ok_or("the keyboard did not answer")?[0] {
            SET => Ok(()),
            UNHANDLED => Err("the keyboard refused the command".into()),
            c => Err(format!("unexpected reply {c:#04x}")),
        }
    }

    /// Sends only what differs from the last successful call, or everything on the first one and
    /// when `all` is set. Fn keys change the lights without this driver knowing, so a choice that
    /// must take effect even if it looks unchanged needs `all`.
    ///
    /// A solid colour may still have to travel: then this returns when to call `stop`.
    pub fn apply(&mut self, want: &Lighting, all: bool) -> Result<Option<Instant>, String> {
        // Both stay empty after an error, so the next call resends everything.
        let (sent, wheel) = (self.sent.take(), self.wheel.take());
        if let (true, Some(hue)) = (want.on, want.solid) {
            let wheel = wheel.filter(|_| !all);
            return self.show(stop_for(hue), want.brightness, wheel);
        }
        let settings = want.settings();
        for (i, (id, value)) in settings.into_iter().enumerate() {
            if all || sent.is_none_or(|s| s[i] != settings[i]) {
                self.set(id, value)?;
            }
        }
        self.sent = Some(settings);
        Ok(None)
    }

    fn show(
        &mut self,
        target: Duration,
        brightness: u8,
        wheel: Option<Wheel>,
    ) -> Result<Option<Instant>, String> {
        if wheel.is_none_or(|w| w.brightness != brightness) {
            self.set(BRIGHTNESS, brightness)?;
        }
        let mut position = Duration::ZERO;
        match wheel {
            Some(w) if w.moving_since.is_none() && w.now().abs_diff(target) <= CLOSE_ENOUGH => {
                position = w.now();
                if w.brightness != brightness {
                    self.set(SPEED, 0)?;
                    sleep(NUDGE);
                    self.set(SPEED, STOPPED)?;
                    position += NUDGE / 4;
                }
                self.wheel = Some(Wheel {
                    brightness,
                    position,
                    moving_since: None,
                });
                return Ok(None);
            }
            // The wheel turns one way only. Going on is quicker than starting again if the colour
            // is still ahead.
            Some(w) if w.now() <= target => {
                position = w.now();
                if w.moving_since.is_none() {
                    self.set(SPEED, MAX_SPEED)?;
                }
            }
            _ => {
                self.set(SPEED, MAX_SPEED)?;
                self.set(EFFECT, OFF)?;
                sleep(RESTART);
                self.set(EFFECT, WHEEL)?;
            }
        }
        let now = Instant::now();
        self.wheel = Some(Wheel {
            brightness,
            position,
            moving_since: Some(now),
        });
        Ok(Some(now + target.saturating_sub(position)))
    }

    /// Stops a travelling colour where it is.
    pub fn stop(&mut self) -> Result<(), String> {
        let Some(wheel) = self.wheel.take() else {
            return Ok(());
        };
        let position = wheel.now();
        self.set(SPEED, STOPPED)?;
        self.wheel = Some(Wheel {
            position,
            moving_since: None,
            ..wheel
        });
        Ok(())
    }

    /// Asks the keyboard to keep the current lighting after it loses power.
    pub fn save(&mut self) -> Result<(), String> {
        // This firmware answers a save with the reply to command 0x01, so only check that it answers.
        let reply = self.link.exchange(&[SAVE], PATIENCE_MS)?;
        reply.map(drop).ok_or("the keyboard did not answer".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hid;

    #[derive(Default)]
    struct Fake {
        log: Vec<Vec<u8>>,
        fail_on: Option<u8>,
        asleep: bool,
    }

    impl Transport for Fake {
        fn exchange(&mut self, m: &[u8], _: u32) -> Result<Option<[u8; 32]>, String> {
            self.log.push(m.to_vec());
            if self.asleep {
                return Ok(None);
            }
            let mut r = [0; 32];
            r[..m.len()].copy_from_slice(m);
            match m[0] {
                PROTOCOL_VERSION => r[2] = 9,
                SET if self.fail_on == Some(m[1]) => r[0] = UNHANDLED,
                SAVE => r[..3].copy_from_slice(&[1, 0, 9]), // what the real keyboard does
                _ => {}
            }
            Ok(Some(r))
        }
    }

    fn board() -> V87<Fake> {
        V87::new(Fake::default())
    }

    #[test]
    fn the_cable_wins_and_only_the_via_interfaces_are_used() {
        let path = |id| format!(r"\\?\hid#vid_320f&{id}#7&1&0&0000");
        let [wired, wireless] = ["pid_5055&mi_01", "pid_5088&mi_01"].map(path);
        let others = ["pid_5055&mi_02", "pid_5088&mi_02"].map(path);
        assert_eq!(locate(&others), Presence::Missing);
        assert_eq!(
            locate(std::slice::from_ref(&wireless)),
            Presence::Wireless(wireless.clone())
        );
        assert_eq!(locate(&[wireless, wired.clone()]), Presence::Wired(wired));
    }

    #[test]
    fn first_apply_sends_everything_with_the_effect_last() {
        let mut b = board();
        let want = Lighting {
            on: true,
            effect: 5,
            brightness: 100,
            speed: 1,
            solid: None,
        };
        b.apply(&want, false).unwrap();
        assert_eq!(b.link.log, [[7, 0x80, 100], [7, 0x82, 1], [7, 0x81, 5]]);
    }

    #[test]
    fn later_applies_send_only_changes() {
        let mut b = board();
        let mut want = Lighting::default();
        b.apply(&want, false).unwrap();
        b.link.log.clear();
        b.apply(&want, false).unwrap();
        assert!(b.link.log.is_empty());
        b.apply(&want, true).unwrap();
        assert_eq!(b.link.log.len(), 3);
        b.link.log.clear();
        want.on = false;
        b.apply(&want, false).unwrap();
        assert_eq!(b.link.log, [[7, 0x81, 0]]);
    }

    #[test]
    fn a_refused_command_is_an_error_and_everything_is_resent() {
        let mut b = board();
        b.link.fail_on = Some(SPEED);
        assert!(b.apply(&Lighting::default(), false).is_err());
        b.link.fail_on = None;
        b.link.log.clear();
        b.apply(&Lighting::default(), false).unwrap();
        assert_eq!(b.link.log.len(), 3);
    }

    #[test]
    fn a_sleeping_keyboard_is_noticed_and_gets_everything_afterwards() {
        let mut b = board();
        b.apply(&Lighting::default(), false).unwrap();
        b.link.asleep = true;
        assert_eq!(b.answers(true), Ok(false));
        let want = Lighting {
            on: false,
            ..Default::default()
        };
        assert!(b.apply(&want, false).is_err());
        b.link.asleep = false;
        assert_eq!(b.answers(false), Ok(true));
        b.link.log.clear();
        b.apply(&want, false).unwrap();
        assert_eq!(b.link.log.len(), 3);
    }

    #[test]
    fn every_hue_has_its_place_on_the_wheel() {
        assert_eq!(stop_for(0), Duration::from_millis(100));
        assert_eq!(stop_for(360), Duration::from_millis(100));
        assert_eq!(stop_for(240), Duration::from_millis(1920));
        assert_eq!(stop_for(150), Duration::from_millis(3510)); // halfway from green to cyan
        assert!((1..359).all(|h| stop_for(h) > stop_for(h + 1) && stop_for(h) < LAP));
    }

    fn solid(hue: u16, brightness: u8) -> Lighting {
        Lighting {
            solid: Some(hue),
            brightness,
            ..Default::default()
        }
    }

    #[test]
    fn a_solid_colour_starts_from_red_and_is_stopped() {
        let mut b = board();
        let start = Instant::now();
        let stop = b.apply(&solid(240, 100), true).unwrap().unwrap();
        // The speed comes before the effect: a stopped keyboard would ignore the effect.
        let sent = [[7, 0x80, 100], [7, 0x82, 3], [7, 0x81, 0], [7, 0x81, 4]];
        assert_eq!(b.link.log, sent);
        assert!(stop - start >= RESTART + stop_for(240));
        b.link.log.clear();
        b.stop().unwrap();
        assert_eq!(b.link.log, [[7, 0x82, 4]]);
    }

    /// A board that stands still on a colour.
    fn showing(hue: u16) -> V87<Fake> {
        let mut b = board();
        b.wheel = Some(Wheel {
            brightness: 100,
            position: stop_for(hue),
            moving_since: None,
        });
        b
    }

    #[test]
    fn the_wheel_goes_on_to_colours_ahead_and_restarts_for_those_behind() {
        let mut b = showing(240);
        assert!(b.apply(&solid(120, 100), false).unwrap().is_some());
        assert_eq!(b.link.log, [[7, 0x82, 3]]);

        let mut b = showing(240);
        assert!(b.apply(&solid(300, 100), false).unwrap().is_some());
        assert_eq!(b.link.log, [[7, 0x82, 3], [7, 0x81, 0], [7, 0x81, 4]]);
    }

    #[test]
    fn brightness_alone_only_nudges_a_solid_colour() {
        let mut b = showing(240);
        assert_eq!(b.apply(&solid(240, 50), false), Ok(None));
        assert_eq!(b.link.log, [[7, 0x80, 50], [7, 0x82, 0], [7, 0x82, 4]]);
        b.link.log.clear();
        assert_eq!(b.apply(&solid(240, 50), false), Ok(None));
        assert!(b.link.log.is_empty());
    }

    #[test]
    fn leaving_a_solid_colour_resends_everything_and_off_beats_the_colour() {
        let mut b = showing(240);
        let mut want = solid(240, 100);
        want.on = false;
        assert_eq!(b.apply(&want, false), Ok(None));
        assert_eq!(b.link.log, [[7, 0x80, 100], [7, 0x82, 2], [7, 0x81, 0]]);
        assert_eq!(b.wheel, None);
    }

    #[test]
    fn save_accepts_the_firmwares_odd_reply() {
        assert!(board().save().is_ok());
    }

    /// Needs the real keyboard: `cargo test -- --ignored`
    #[test]
    #[ignore]
    fn real_keyboard_accepts_lighting() {
        let (Presence::Wired(path) | Presence::Wireless(path)) = locate(&hid::paths()) else {
            panic!("V87 is not connected")
        };
        let mut b = V87::open(&path).unwrap();
        assert_eq!(b.answers(true), Ok(true), "press a key to wake it");
        b.apply(&Lighting::default(), true).unwrap();
    }
}
