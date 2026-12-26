//! Colorful iGame RTX 3080 Ti Advanced. Its lights are run by a small chip on the card's I2C bus,
//! which NVIDIA's own driver library lets any program reach.
//!
//! The commands come from the OpenRGB project and were checked on this card with a camera on
//! 2026-12-14. The chip can't report what it shows.

use std::ffi::c_void;
use std::mem::transmute;
use std::ptr::null_mut;
use std::sync::OnceLock;

use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows_sys::w;

use crate::light::{BRIGHTEST, Effect, FASTEST, Light};

/// PCI subsystem: card model 140A by Colorful (7377). Other cards may have something else, such as
/// a voltage controller, at the same address, so nothing is sent to them.
const CARD: u32 = 0x140A_7377;
const ADDRESS: u8 = 0x61;
const PORT: u8 = 1;

const HEADER: [u8; 2] = [0xAA, 0xEF];
const HELLO: [u8; 4] = [0x81, 0x02, 0x1C, 0x02];

pub const EFFECTS: [Effect; 3] = [Effect::Steady, Effect::Breathing, Effect::Rainbow];

type Gpu = *mut c_void;

/// NV_I2C_INFO_V3 in NVIDIA's documentation.
#[repr(C)]
struct Transfer {
    version: u32,
    display_mask: u32,
    is_ddc_port: u8,
    address: u8,
    register: *mut u8,
    register_size: u32,
    data: *mut u8,
    size: u32,
    speed: u32,
    speed_khz: u32,
    port: u8,
    port_is_set: u32,
}

type Function = unsafe extern "C" fn();
type Query = unsafe extern "C" fn(u32) -> Option<Function>;
type Initialize = unsafe extern "C" fn() -> i32;
type List = unsafe extern "C" fn(*mut [Gpu; 64], *mut u32) -> i32;
type Identify = unsafe extern "C" fn(Gpu, *mut u32, *mut u32, *mut u32, *mut u32) -> i32;
type Transceive = unsafe extern "C" fn(Gpu, *mut Transfer, *mut u32) -> i32;

struct Nvapi {
    list: List,
    identify: Identify,
    write: Transceive,
    read: Transceive,
}

impl Nvapi {
    /// `None` without an NVIDIA driver.
    fn get() -> Option<&'static Self> {
        static NVAPI: OnceLock<Option<Nvapi>> = OnceLock::new();
        NVAPI.get_or_init(Self::load).as_ref()
    }

    fn load() -> Option<Self> {
        // SAFETY: the library is only taken from the Windows folder and never unloaded. The numbers
        // and signatures are NVIDIA's published ones.
        unsafe {
            let name = w!("nvapi64.dll");
            let library = LoadLibraryExW(name, null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            if library.is_null() {
                return None;
            }
            let query = GetProcAddress(library, c"nvapi_QueryInterface".as_ptr().cast())?;
            let query = transmute::<unsafe extern "system" fn() -> isize, Query>(query);
            let initialize = transmute::<Function, Initialize>(query(0x0150_E828)?);
            if initialize() != 0 {
                return None;
            }
            Some(Self {
                list: transmute::<Function, List>(query(0xE5AC_921F)?),
                identify: transmute::<Function, Identify>(query(0x2DDF_B66E)?),
                write: transmute::<Function, Transceive>(query(0x283A_C65A)?),
                read: transmute::<Function, Transceive>(query(0x4D7B_0709)?),
            })
        }
    }

    fn cards(&self) -> Vec<Gpu> {
        let mut list = [null_mut(); 64];
        let mut count = 0;
        // SAFETY: the driver never returns more than 64 cards.
        match unsafe { (self.list)(&mut list, &mut count) } {
            0 => list[..(count as usize).min(64)].to_vec(),
            _ => Vec::new(),
        }
    }

    fn subsystem(&self, gpu: Gpu) -> Option<u32> {
        let (mut device, mut subsystem, mut revision, mut extra) = (0, 0, 0, 0);
        // SAFETY: `gpu` comes from `cards`.
        let result =
            unsafe { (self.identify)(gpu, &mut device, &mut subsystem, &mut revision, &mut extra) };
        (result == 0).then_some(subsystem)
    }
}

pub struct Card {
    nvapi: &'static Nvapi,
    gpu: Gpu,
}

impl Card {
    /// Finds the card, or `None` if this PC has another one.
    pub fn open() -> Result<Option<Self>, String> {
        let Some(nvapi) = Nvapi::get() else {
            return Ok(None);
        };
        let gpu = nvapi
            .cards()
            .into_iter()
            .find(|gpu| nvapi.subsystem(*gpu) == Some(CARD));
        let Some(gpu) = gpu else {
            return Ok(None);
        };
        let card = Self { nvapi, gpu };
        card.send(&HELLO)?;
        let mut reply = [0; 64];
        card.transfer(nvapi.read, &mut reply)?;
        if reply[..2] != HEADER || reply[2] != HELLO[0] {
            return Err("its light controller gave an unexpected answer".into());
        }
        Ok(Some(card))
    }

    pub fn apply(&self, light: &Light) -> Result<(), String> {
        self.send(&command(light))
    }

    fn send(&self, command: &[u8]) -> Result<(), String> {
        self.transfer(self.nvapi.write, &mut packet(command))
    }

    fn transfer(&self, transceive: Transceive, data: &mut [u8]) -> Result<(), String> {
        let mut info = Transfer {
            version: size_of::<Transfer>() as u32 | 3 << 16,
            display_mask: 0,
            is_ddc_port: 0,
            address: ADDRESS << 1,
            register: null_mut(),
            register_size: 0,
            data: data.as_mut_ptr(),
            size: data.len() as u32,
            speed: 0xFFFF, // deprecated, use `speed_khz`
            speed_khz: 0,  // the default
            port: PORT,
            port_is_set: 1,
        };
        let mut unknown = 0;
        // SAFETY: `info` describes `data`, and the driver is done with both when this returns.
        match unsafe { transceive(self.gpu, &mut info, &mut unknown) } {
            0 => Ok(()),
            e => Err(format!("the graphics card refused the command ({e})")),
        }
    }
}

fn command(light: &Light) -> Vec<u8> {
    const SET: [u8; 2] = [0x12, 0x03];
    let [r, g, b] = light.rgb();
    let part = |v: u8| (u16::from(v) * u16::from(light.brightness) / u16::from(BRIGHTEST)) as u8;
    let speed = light.speed.min(FASTEST);
    let mode: &[u8] = match light.effect {
        _ if !light.on => &[0],
        Effect::Breathing => {
            // Seconds to brighten and to stay bright, then to darken and to stay dark. They don't
            // keep to these numbers: a breath takes 5, 3 and 2 seconds here.
            let [change, stay] = [[1, 2], [1, 1], [2, 1]][usize::from(speed)];
            &[
                2,
                part(r),
                part(g),
                part(b),
                0x00,
                0xFF,
                0x78,
                0,
                0x78,
                0,
                change,
                stay,
                change,
                stay,
            ]
        }
        Effect::Rainbow => &[3, 0, 0, 0x68, 1, part(255), 1, 7 - 2 * speed, 0],
        _ => &[1, part(255), r, g, b],
    };
    [&SET, mode].concat()
}

/// Adds the header and the checksum.
fn packet(command: &[u8]) -> Vec<u8> {
    let mut packet = [&HEADER, command].concat();
    let sum: u16 = packet.iter().copied().map(u16::from).sum();
    packet.extend(sum.to_le_bytes());
    packet
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_match_those_tried_on_the_card() {
        let mut light = Light {
            hue: Some(240),
            ..Default::default()
        };
        assert_eq!(command(&light), [0x12, 3, 1, 255, 0, 0, 255]);
        light.brightness = 2;
        assert_eq!(command(&light), [0x12, 3, 1, 51, 0, 0, 255]);
        light.effect = Effect::Breathing;
        light.speed = 0;
        let breathing = [2, 0, 0, 51, 0, 0xFF, 0x78, 0, 0x78, 0, 1, 2, 1, 2];
        assert_eq!(command(&light)[2..], breathing);
        light.effect = Effect::Rainbow;
        light.speed = 2;
        assert_eq!(command(&light)[2..], [3, 0, 0, 0x68, 1, 51, 1, 3, 0]);
        light.on = false;
        assert_eq!(command(&light), [0x12, 3, 0]);
    }

    #[test]
    fn packets_end_with_their_sum() {
        let packet = packet(&HELLO);
        assert_eq!(packet, [0xAA, 0xEF, 0x81, 2, 0x1C, 2, 0x3A, 0x02]);
    }

    /// Needs the real card: `cargo test -- --ignored`
    #[test]
    #[ignore]
    fn real_card_answers() {
        assert!(Card::open().unwrap().is_some());
    }
}
