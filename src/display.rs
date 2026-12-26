//! The connected monitors, and the logo on the front of the ASUS one. The logo has nothing to do with
//! the lights on the back: it is a setting of the monitor, changed over the video cable (DDC/CI).
//!
//! ASUS calls it "Power Indicator" in its own tool. Bit 0 of setting 0xFC switches it, the other bits
//! do something else. Never write 0xFD or other settings nearby: one of them starts pixel cleaning.

use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::thread::sleep;
use std::time::Duration;

use windows_sys::Win32::{
    Devices::Display::{
        DestroyPhysicalMonitors, GetNumberOfPhysicalMonitorsFromHMONITOR,
        GetPhysicalMonitorsFromHMONITOR, GetVCPFeatureAndVCPFeatureReply, PHYSICAL_MONITOR,
        SetVCPFeature,
    },
    Foundation::{HANDLE, LPARAM, RECT},
    Graphics::Gdi::{
        DISPLAY_DEVICEW, EnumDisplayDevicesW, EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR,
        MONITORINFOEXW,
    },
    UI::WindowsAndMessaging::EDD_GET_DEVICE_INTERFACE_NAME,
};

/// Part of the names Windows gives the two monitors.
pub const ASUS: &str = "AUS27F2";
pub const SAMSUNG: &str = "SAM0E16";

const LOGO: u8 = 0xFC;
const LOGO_ON: u32 = 1;
/// Answers get lost now and then.
const TRIES: usize = 4;
const WRITES: usize = 2;
/// How often to look whether a change has arrived. Each look takes a tenth of a second.
const CHECKS: usize = 6;
const PAUSE: Duration = Duration::from_millis(60);

pub struct Screen {
    handle: HMONITOR,
    name: String,
}

/// The monitors that show a part of the desktop. Asking for them takes no time.
pub fn screens() -> Vec<Screen> {
    unsafe extern "system" fn collect(
        handle: HMONITOR,
        _: HDC,
        _: *mut RECT,
        found: LPARAM,
    ) -> windows_sys::core::BOOL {
        // SAFETY: `found` is the list below, which outlives the enumeration.
        unsafe { (*(found as *mut Vec<HMONITOR>)).push(handle) };
        1
    }
    let mut handles: Vec<HMONITOR> = Vec::new();
    // SAFETY: the callback matches the expected type and only runs during this call.
    unsafe {
        EnumDisplayMonitors(
            null_mut(),
            null(),
            Some(collect),
            &raw mut handles as LPARAM,
        )
    };

    let mut screens = Vec::new();
    for handle in handles {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        // SAFETY: the size tells Windows that this is the long version of the structure.
        if unsafe { GetMonitorInfoW(handle, (&raw mut info).cast()) } == 0 {
            continue;
        }
        // Monitors that show the same picture share a handle.
        for number in 0.. {
            let mut device = DISPLAY_DEVICEW {
                cb: size_of::<DISPLAY_DEVICEW>() as u32,
                ..Default::default()
            };
            let flags = EDD_GET_DEVICE_INTERFACE_NAME;
            // SAFETY: `szDevice` ends with a zero, and `cb` holds the size of `device`.
            let name = info.szDevice.as_ptr();
            if unsafe { EnumDisplayDevicesW(name, number, &raw mut device, flags) } == 0 {
                break;
            }
            let end = device.DeviceID.iter().position(|c| *c == 0);
            let name = String::from_utf16_lossy(&device.DeviceID[..end.unwrap_or(0)]);
            screens.push(Screen { handle, name });
        }
    }
    screens
}

impl Screen {
    pub fn is(&self, model: &str) -> bool {
        self.name.contains(model)
    }

    /// Whether the logo is lit.
    pub fn logo(&self) -> Result<bool, String> {
        Ok(Cable::open(self.handle)?.read()? & LOGO_ON != 0)
    }

    pub fn set_logo(&self, on: bool) -> Result<(), String> {
        let cable = Cable::open(self.handle)?;
        let before = cable.read()?;
        let after = with_logo(before, on);
        if after == before {
            return Ok(());
        }
        for _ in 0..WRITES {
            // SAFETY: the handle is open for as long as `cable` lives.
            unsafe { SetVCPFeature(cable.handle(), LOGO, after) };
            // The monitor gives the old value for another 0.15 s. Writing again starts that anew.
            for _ in 0..CHECKS {
                sleep(PAUSE);
                if cable.read()? == after {
                    return Ok(());
                }
            }
        }
        Err("the monitor did not take it".into())
    }
}

/// The same setting with only the logo changed.
fn with_logo(setting: u32, on: bool) -> u32 {
    if on {
        setting | LOGO_ON
    } else {
        setting & !LOGO_ON
    }
}

/// An open line to one monitor.
struct Cable(PHYSICAL_MONITOR);

impl Cable {
    fn open(handle: HMONITOR) -> Result<Self, String> {
        let mut count = 0;
        // SAFETY: both calls only write to the variables given here, and only one monitor is asked for.
        unsafe { GetNumberOfPhysicalMonitorsFromHMONITOR(handle, &raw mut count) };
        if count != 1 {
            return Err("it can't be reached while both monitors show the same picture".into());
        }
        let mut monitor = PHYSICAL_MONITOR::default();
        if unsafe { GetPhysicalMonitorsFromHMONITOR(handle, 1, &raw mut monitor) } == 0 {
            return Err("it can't be reached over the video cable".into());
        }
        Ok(Self(monitor))
    }

    fn handle(&self) -> HANDLE {
        self.0.hPhysicalMonitor // a copy, because the structure is packed
    }

    fn read(&self) -> Result<u32, String> {
        for _ in 0..TRIES {
            let (mut now, mut most) = (0, 0);
            // SAFETY: the handle is open, and the type of the setting isn't needed.
            let answered = unsafe {
                GetVCPFeatureAndVCPFeatureReply(
                    self.handle(),
                    LOGO,
                    null_mut(),
                    &raw mut now,
                    &raw mut most,
                )
            };
            if answered != 0 {
                return if most & LOGO_ON != 0 {
                    Ok(now)
                } else {
                    Err("the monitor doesn't have this setting".into())
                };
            }
            sleep(PAUSE);
        }
        Err("the monitor doesn't answer over the video cable".into())
    }
}

impl Drop for Cable {
    fn drop(&mut self) {
        // SAFETY: opened in `open` and not used any more.
        unsafe { DestroyPhysicalMonitors(1, &raw const self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_logo_changes() {
        assert_eq!(with_logo(0b10110, true), 0b10111);
        assert_eq!(with_logo(0b10111, true), 0b10111);
        assert_eq!(with_logo(0b10111, false), 0b10110);
        assert_eq!(with_logo(0, false), 0);
    }

    /// Switches the real logo off and on again: `cargo test -- --ignored real_logo --nocapture`
    #[test]
    #[ignore = "needs the monitor"]
    fn real_logo() {
        let screens = screens();
        for s in &screens {
            println!("{}", s.name);
        }
        assert!(screens.iter().any(|s| s.is(SAMSUNG)));
        let asus = screens.iter().find(|s| s.is(ASUS)).unwrap();
        let before = asus.logo().unwrap();
        for on in [!before, before] {
            asus.set_logo(on).unwrap();
            assert_eq!(asus.logo(), Ok(on));
            sleep(Duration::from_secs(3));
        }
    }
}
