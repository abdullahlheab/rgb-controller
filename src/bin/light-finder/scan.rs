//! Lists the devices of a PC that could have lights. It only reads what Windows already knows: no
//! device gets a command or is even asked anything, because an unknown one might react badly.
//!
//! Serial numbers and the names of the PC and its user are left out, since the report gets sent on.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GETIDLIST_FILTER_PRESENT, CM_Get_DevNode_PropertyW, CM_Get_Device_ID_List_SizeW,
    CM_Get_Device_ID_ListW, CM_LOCATE_DEVNODE_NORMAL, CM_Locate_DevNodeW, CR_SUCCESS,
};
use windows_sys::Win32::Devices::HumanInterfaceDevice::{
    HIDP_CAPS, HIDP_STATUS_SUCCESS, HidD_FreePreparsedData, HidD_GetPreparsedData, HidP_GetCaps,
};
use windows_sys::Win32::Devices::Properties::{
    DEVPKEY_Device_BusReportedDeviceDesc, DEVPKEY_Device_DeviceDesc, DEVPKEY_Device_HardwareIds,
};
use windows_sys::Win32::Foundation::{
    CloseHandle, DEVPROPKEY, ERROR_SUCCESS, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ,
    RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW,
};
use windows_sys::Win32::System::SystemInformation::{GetSystemFirmwareTable, RSMB};

/// Makers whose USB devices usually have lights, by USB vendor number. Those with a question mark
/// sell chips that other brands build in, so the name says little about the device.
const MAKERS: [(&str, &str); 36] = [
    ("0416", "Nuvoton?"),
    ("046D", "Logitech"),
    ("048D", "ITE (often Gigabyte)"),
    ("0483", "STMicroelectronics?"),
    ("04D9", "Holtek?"),
    ("0951", "Kingston / HyperX"),
    ("03F0", "HP / HyperX"),
    ("0B05", "ASUS"),
    ("0C45", "Sonix?"),
    ("0CF2", "ENE (often Lian Li)"),
    ("0DB0", "MSI"),
    ("1038", "SteelSeries"),
    ("1044", "Gigabyte"),
    ("1209", "Open hardware?"),
    ("1462", "MSI"),
    ("1532", "Razer"),
    ("1A2C", "Semico?"),
    ("1A86", "QinHeng?"),
    ("1B1C", "Corsair"),
    ("1E71", "NZXT"),
    ("24AE", "Rapoo"),
    ("2516", "Cooler Master"),
    ("258A", "Sino Wealth?"),
    ("264A", "Thermaltake"),
    ("26CE", "ASRock"),
    ("2E8A", "Raspberry Pi?"),
    ("3151", "Royuan (often Akko, Epomaker)"),
    ("31E3", "Wooting"),
    ("320F", "Evision?"),
    ("3434", "Keychron"),
    ("3554", "Compx?"),
    ("3633", "DeepCool"),
    ("3842", "EVGA"),
    ("2341", "Arduino"),
    ("054C", "Sony"),
    ("057E", "Nintendo"),
];

/// Makers of graphics cards, by PCI vendor number.
const CARD_MAKERS: [(&str, &str); 16] = [
    ("1002", "AMD"),
    ("1028", "Dell"),
    ("103C", "HP"),
    ("1043", "ASUS"),
    ("10B0", "Gainward"),
    ("10DE", "NVIDIA"),
    ("1458", "Gigabyte"),
    ("1462", "MSI"),
    ("148C", "PowerColor"),
    ("1569", "Palit"),
    ("1849", "ASRock"),
    ("196E", "PNY"),
    ("19DA", "Zotac"),
    ("1DA2", "Sapphire"),
    ("3842", "EVGA"),
    ("7377", "Colorful"),
];

/// Parts of the names of programs that control lights or screens on devices.
const PROGRAMS: [&str; 45] = [
    "ajazz",
    "akko",
    "alienware command",
    "argb",
    "armoury crate",
    "aula",
    "aura",
    "ballistix",
    "ckb",
    "cooler master",
    "deepcool",
    "dygma",
    "epomaker",
    "evga precision",
    "fury ctrl",
    "g hub",
    "gaming keyboard",
    "gigabyte control",
    "icue",
    "jonsbo",
    "keyboard driver",
    "l-connect",
    "led keeper",
    "logitech gaming",
    "lian li",
    "masterplus",
    "msi center",
    "mystic light",
    "ngenuity",
    "nzxt",
    "openrgb",
    "phanteks",
    "polychrome",
    "razer",
    "redragon",
    "rgb",
    "royal kludge",
    "signalrgb",
    "steelseries",
    "thermalright",
    "trcc",
    "trident z",
    "tt gaming",
    "valkyrie",
    "xtreme gaming",
];

const VENDOR_PAGES: u16 = 0xFF00;
/// Windows' own standard for lights.
const LAMP_PAGE: u16 = 0x59;
const DESKTOP_PAGE: u16 = 0x01;
const MOUSE: u16 = 0x02;
const KEYBOARD: u16 = 0x06;

pub struct Report {
    /// Motherboard, memory, graphics cards and monitors, as (kind, name).
    pub parts: Vec<(&'static str, String)>,
    pub devices: Vec<Device>,
    pub programs: Vec<String>,
}

/// Everything plugged in with the same USB vendor and product number.
#[derive(Default)]
pub struct Device {
    pub id: String,
    pub name: String,
    /// How many of them there are.
    pub count: usize,
    channels: Vec<Channel>,
}

/// One HID interface of a device.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Channel {
    number: String,
    page: u16,
    usage: u16,
    /// The longest input, output and feature report, in bytes.
    sizes: Option<(u16, u16, u16)>,
}

impl Device {
    pub fn maker(&self) -> Option<&'static str> {
        lookup(&MAKERS, &self.id[..4])
    }

    /// Lights are almost always set over a channel of the maker's own, so anything without one is
    /// only worth a look when the maker is known for lights.
    pub fn could_have_lights(&self) -> bool {
        let plain_hub = self.channels.is_empty() && self.name.contains("Hub");
        (self.maker().is_some() && !plain_hub)
            || self.channels.iter().any(|c| {
                c.page >= VENDOR_PAGES
                    || c.page == LAMP_PAGE
                    || (c.page == DESKTOP_PAGE && [MOUSE, KEYBOARD].contains(&c.usage))
            })
    }

    pub fn works_with_windows(&self) -> bool {
        self.channels.iter().any(|c| c.page == LAMP_PAGE)
    }
}

pub fn run() -> Report {
    let nodes = nodes();
    let mut parts = vec![("Motherboard", motherboard())];
    parts.extend(memory().into_iter().map(|m| ("Memory", m)));
    parts.dedup(); // sticks are mostly sold in sets
    parts.extend(
        nodes
            .iter()
            .filter_map(graphics_card)
            .map(|c| ("Graphics card", c)),
    );
    parts.extend(nodes.iter().filter_map(monitor).map(|m| ("Monitor", m)));
    Report {
        parts,
        devices: devices(&nodes),
        programs: programs(),
    }
}

impl Report {
    pub fn text(&self) -> String {
        let mut text = String::from("LIGHT FINDER REPORT, VERSION 1\n\nPC\n");
        for (kind, name) in &self.parts {
            _ = writeln!(text, "  {kind}: {name}");
        }
        for (title, wanted) in [("COULD HAVE LIGHTS", true), ("OTHER DEVICES", false)] {
            _ = writeln!(text, "\n{title}");
            for device in self
                .devices
                .iter()
                .filter(|d| d.could_have_lights() == wanted)
            {
                let maker = device.maker().unwrap_or("maker not in the list");
                _ = write!(text, "  {} {} ({maker})", device.id, device.name);
                if device.count > 1 {
                    _ = write!(text, " x{}", device.count);
                }
                text.push('\n');
                for c in &device.channels {
                    let sizes = c.sizes.map_or("not readable".into(), |(i, o, f)| {
                        format!("in {i}, out {o}, feature {f}")
                    });
                    let Channel {
                        number,
                        page,
                        usage,
                        ..
                    } = c;
                    _ = writeln!(
                        text,
                        "      {number} page {page:04X} usage {usage:04X}: {sizes}"
                    );
                }
            }
        }
        text.push_str("\nLIGHT PROGRAMS INSTALLED\n");
        for program in &self.programs {
            _ = writeln!(text, "  {program}");
        }
        text
    }
}

/// A device as Windows lists it. A USB device has one of these for itself and more for its parts.
struct Node {
    /// The last part can be a serial number, so this must not end up in the report.
    path: String,
    hardware: Vec<String>,
    /// What the device calls itself.
    own_name: Option<String>,
    /// What Windows or its driver calls it.
    windows_name: Option<String>,
}

fn nodes() -> Vec<Node> {
    let flags = CM_GETIDLIST_FILTER_PRESENT;
    let mut length = 0;
    // SAFETY: `list` is as long as the length passed with it.
    let list = unsafe {
        if CM_Get_Device_ID_List_SizeW(&mut length, null(), flags) != CR_SUCCESS {
            return Vec::new();
        }
        length += 1000; // in case something gets plugged in between the two calls
        let mut list = vec![0u16; length as usize];
        if CM_Get_Device_ID_ListW(null(), list.as_mut_ptr(), length, flags) != CR_SUCCESS {
            return Vec::new();
        }
        list
    };
    texts(&list).into_iter().filter_map(node).collect()
}

fn node(path: String) -> Option<Node> {
    let mut number = 0;
    // SAFETY: the path ends with a zero.
    let found =
        unsafe { CM_Locate_DevNodeW(&mut number, wide(&path).as_ptr(), CM_LOCATE_DEVNODE_NORMAL) };
    let first = |key| property(number, key).into_iter().next();
    (found == CR_SUCCESS).then(|| Node {
        hardware: property(number, &DEVPKEY_Device_HardwareIds),
        own_name: first(&DEVPKEY_Device_BusReportedDeviceDesc),
        windows_name: first(&DEVPKEY_Device_DeviceDesc),
        path: path.to_uppercase(),
    })
}

/// A property of a device that consists of one or more texts. Empty if it doesn't have it.
fn property(node: u32, key: &DEVPROPKEY) -> Vec<String> {
    let (mut kind, mut size) = (0, 0);
    // SAFETY: the first call only asks for the size in bytes, which the list then has.
    unsafe {
        CM_Get_DevNode_PropertyW(node, key, &mut kind, null_mut(), &mut size, 0);
        let mut value = vec![0u16; (size as usize).div_ceil(2)];
        let into = value.as_mut_ptr().cast();
        if size == 0
            || CM_Get_DevNode_PropertyW(node, key, &mut kind, into, &mut size, 0) != CR_SUCCESS
        {
            return Vec::new();
        }
        texts(&value)
    }
}

fn devices(nodes: &[Node]) -> Vec<Device> {
    let mut found: BTreeMap<String, Device> = BTreeMap::new();
    for node in nodes {
        let Some(id) = usb_id(&node.path) else {
            continue;
        };
        let device = found.entry(id.clone()).or_insert_with(|| Device {
            id,
            ..Default::default()
        });
        // The parts of a USB device also start with USB, but carry the number of the part.
        let whole = node.path.starts_with("USB\\") && !node.path.contains("&MI_");
        device.count += usize::from(whole);
        let name = node.own_name.as_ref().or(node.windows_name.as_ref());
        if let Some(name) = name
            && (whole || device.name.is_empty())
        {
            device.name = name.trim().to_owned();
        }
        if node.path.starts_with("HID\\")
            && let Some((page, usage)) = node.hardware.iter().find_map(|h| page_and_usage(h))
        {
            device.channels.push(Channel {
                number: part_number(&node.path),
                page,
                usage,
                sizes: report_sizes(&node.path),
            });
        }
    }
    for device in found.values_mut() {
        device.channels.sort();
        device.channels.dedup();
    }
    found.into_values().collect()
}

/// "1462:7C91" from `USB\VID_1462&PID_7C91\...`, or from the longer form that Bluetooth devices have,
/// `HID\{...}_DEV_VID&02046D_PID&B369_...`, where the first two digits are not part of the number.
fn usb_id(path: &str) -> Option<String> {
    let number = |start: &str| {
        let rest = &path[path.find(start)? + start.len()..];
        let digits = rest
            .find(|c: char| !c.is_ascii_hexdigit())
            .unwrap_or(rest.len());
        rest[..digits].get(digits.checked_sub(4)?..)
    };
    let vendor = number("VID_").or_else(|| number("VID&"))?;
    let product = number("PID_").or_else(|| number("PID&"))?;
    Some(format!("{vendor}:{product}"))
}

/// "MI_01 COL02" from `HID\VID_1462&PID_7C91&MI_01&COL02\...`.
fn part_number(path: &str) -> String {
    let device = path.split('\\').nth(1).unwrap_or_default();
    let parts = device
        .split('&')
        .filter(|p| p.starts_with("MI_") || p.starts_with("COL"));
    let number = parts.collect::<Vec<_>>().join(" ");
    if number.is_empty() {
        "only one".into()
    } else {
        number
    }
}

/// From `HID_DEVICE_UP:FF60_U:0061`.
fn page_and_usage(hardware: &str) -> Option<(u16, u16)> {
    let (page, usage) = hardware.strip_prefix("HID_DEVICE_UP:")?.split_once("_U:")?;
    let number = |text| u16::from_str_radix(text, 16).ok();
    Some((number(page)?, number(usage)?))
}

/// Windows keeps these from when the device was plugged in, so asking doesn't reach the device.
fn report_sizes(path: &str) -> Option<(u16, u16, u16)> {
    const HID: &str = "{4d1e55b2-f16f-11cf-88cb-001111000030}";
    let path = wide(&format!(r"\\?\{}#{HID}", path.replace('\\', "#")));
    // SAFETY: the path ends with a zero. Opened without the right to read or write.
    unsafe {
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
        let file = CreateFileW(
            path.as_ptr(),
            0,
            share,
            null(),
            OPEN_EXISTING,
            0,
            null_mut(),
        );
        if file == INVALID_HANDLE_VALUE {
            return None;
        }
        let (mut data, mut caps) = (0, HIDP_CAPS::default());
        let mut read = false;
        if HidD_GetPreparsedData(file, &mut data) {
            read = HidP_GetCaps(data, &mut caps) == HIDP_STATUS_SUCCESS;
            HidD_FreePreparsedData(data);
        }
        CloseHandle(file);
        let HIDP_CAPS {
            InputReportByteLength: input,
            OutputReportByteLength: output,
            FeatureReportByteLength: feature,
            ..
        } = caps;
        read.then_some((input, output, feature))
    }
}

fn graphics_card(node: &Node) -> Option<String> {
    // Class 03 is graphics. The longest name, which comes first, also has who built the card.
    if !node.path.starts_with("PCI\\") || !node.hardware.iter().any(|h| h.contains("&CC_03")) {
        return None;
    }
    let chip = node.windows_name.as_deref().unwrap_or("unknown");
    let numbers = node.hardware.first()?.trim_start_matches("PCI\\");
    let builder = numbers
        .split('&')
        .find_map(|p| p.strip_prefix("SUBSYS_")?.get(4..8))
        .and_then(|id| lookup(&CARD_MAKERS, id))
        .unwrap_or("builder not in the list");
    Some(format!("{chip} by {builder} ({numbers})"))
}

fn monitor(node: &Node) -> Option<String> {
    let model = node.path.strip_prefix("DISPLAY\\")?.split('\\').next()?;
    let key = format!(
        r"SYSTEM\CurrentControlSet\Enum\{}\Device Parameters",
        node.path
    );
    let name = binary(HKEY_LOCAL_MACHINE, &key, "EDID").and_then(|edid| monitor_name(&edid));
    Some(format!(
        "{} ({model})",
        name.as_deref().unwrap_or("no name")
    ))
}

/// Monitors describe themselves in four blocks of 18 bytes. The one of type 0xFC is the name.
fn monitor_name(edid: &[u8]) -> Option<String> {
    let blocks = edid.get(54..126)?.as_chunks::<18>().0;
    let name = blocks.iter().find(|b| b[..4] == [0, 0, 0, 0xFC])?;
    Some(String::from_utf8_lossy(&name[5..]).trim().to_owned())
}

fn motherboard() -> String {
    let value = |name| {
        text(
            HKEY_LOCAL_MACHINE,
            r"HARDWARE\DESCRIPTION\System\BIOS",
            name,
        )
        .unwrap_or_default()
    };
    let (maker, board) = (value("BaseBoardManufacturer"), value("BaseBoardProduct"));
    let (seller, pc) = (value("SystemManufacturer"), value("SystemProductName"));
    format!("{maker} {board} (PC: {seller} {pc})")
}

/// The maker and part number of each memory stick, which tell whether it has lights.
fn memory() -> Vec<String> {
    // SAFETY: the first call only asks for the size, which the table then has.
    let table = unsafe {
        let size = GetSystemFirmwareTable(RSMB, 0, null_mut(), 0);
        let mut table = vec![0u8; size as usize];
        GetSystemFirmwareTable(RSMB, 0, table.as_mut_ptr(), size);
        table
    };
    memory_sticks(table.get(8..).unwrap_or_default())
}

/// The table is a row of records: type, length of the fixed part, two bytes, the rest of the fixed
/// part, then its texts. Each text ends with a zero and the record with another one.
fn memory_sticks(mut table: &[u8]) -> Vec<String> {
    const STICK: u8 = 17;
    let mut sticks = Vec::new();
    while let [kind, length, ..] = *table
        && let Some(after) = table.get(length as usize..)
        && length >= 4
    {
        let Some(end) = after.windows(2).position(|w| w == [0, 0]) else {
            break;
        };
        let texts: Vec<_> = after[..end]
            .split(|b| *b == 0)
            .map(String::from_utf8_lossy)
            .collect();
        if kind == STICK && length > 0x1A && table[0x0C..0x0E] != [0, 0] {
            // The fixed part holds the number of the text, counted from 1.
            let text = |at: usize| {
                let number = (table[at] as usize).checked_sub(1)?;
                Some(texts.get(number)?.trim())
            };
            let maker = text(0x17).filter(|m| *m != "Unknown").unwrap_or_default();
            let part = text(0x1A).unwrap_or("no name");
            sticks.push(format!("{maker} {part}").trim().to_owned());
        }
        table = &after[end + 2..];
    }
    sticks
}

/// Only programs for lights, as a full list would say a lot about the person.
fn programs() -> Vec<String> {
    const UNINSTALL: &str = r"Microsoft\Windows\CurrentVersion\Uninstall";
    const STORE: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages";
    let mut names = Vec::new();
    for (root, key) in [
        (HKEY_LOCAL_MACHINE, format!(r"SOFTWARE\{UNINSTALL}")),
        (
            HKEY_LOCAL_MACHINE,
            format!(r"SOFTWARE\WOW6432Node\{UNINSTALL}"),
        ),
        (HKEY_CURRENT_USER, format!(r"Software\{UNINSTALL}")),
    ] {
        let programs = keys_in(root, &key).into_iter();
        names.extend(programs.filter_map(|p| text(root, &format!(r"{key}\{p}"), "DisplayName")));
    }
    let apps = keys_in(HKEY_CURRENT_USER, STORE).into_iter();
    names.extend(apps.filter_map(|a| Some(a.split('_').next()?.to_owned())));
    names.retain(|name| {
        let name = name.to_lowercase();
        PROGRAMS.iter().any(|p| name.contains(p))
    });
    names.sort();
    names.dedup();
    names
}

fn lookup(list: &[(&str, &'static str)], id: &str) -> Option<&'static str> {
    list.iter().find(|(i, _)| *i == id).map(|(_, name)| *name)
}

fn text(root: HKEY, key: &str, name: &str) -> Option<String> {
    let bytes = value(root, key, name, RRF_RT_REG_SZ)?;
    let wide: Vec<u16> = bytes
        .as_chunks()
        .0
        .iter()
        .map(|b| u16::from_le_bytes(*b))
        .collect();
    texts(&wide).into_iter().next()
}

fn binary(root: HKEY, key: &str, name: &str) -> Option<Vec<u8>> {
    value(root, key, name, RRF_RT_REG_BINARY)
}

fn value(root: HKEY, key: &str, name: &str, kind: u32) -> Option<Vec<u8>> {
    let (key, name, mut size) = (wide(key), wide(name), 0);
    let get = |into: *mut u8, size: &mut u32| {
        // SAFETY: the names end with a zero, and `into` is null or has room for `size` bytes.
        let result = unsafe {
            RegGetValueW(
                root,
                key.as_ptr(),
                name.as_ptr(),
                kind,
                null_mut(),
                into.cast(),
                size,
            )
        };
        result == ERROR_SUCCESS
    };
    if !get(null_mut(), &mut size) {
        return None;
    }
    let mut bytes = vec![0; size as usize];
    get(bytes.as_mut_ptr(), &mut size).then_some(bytes)
}

fn keys_in(root: HKEY, key: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut open = null_mut();
    // SAFETY: the key is closed again, and each name fits, since 255 letters is the most allowed.
    unsafe {
        if RegOpenKeyExW(root, wide(key).as_ptr(), 0, KEY_READ, &mut open) != ERROR_SUCCESS {
            return names;
        }
        for index in 0.. {
            let (mut name, mut length) = ([0u16; 256], 256);
            let (none, into) = (null_mut(), name.as_mut_ptr());
            if RegEnumKeyExW(
                open,
                index,
                into,
                &mut length,
                null(),
                none,
                null_mut(),
                null_mut(),
            ) != ERROR_SUCCESS
            {
                break;
            }
            names.push(String::from_utf16_lossy(&name[..length as usize]));
        }
        RegCloseKey(open);
    }
    names
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Splits a list of texts that each end with a zero.
fn texts(list: &[u16]) -> Vec<String> {
    list.split(|c| *c == 0)
        .filter(|t| !t.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_numbers_are_found() {
        assert_eq!(
            usb_id(r"USB\VID_1462&PID_7C91\A02020").as_deref(),
            Some("1462:7C91")
        );
        let bluetooth =
            r"HID\{00001812-0000-1000-8000-00805F9B34FB}_DEV_VID&02046D_PID&B369_REV&0015\9&1";
        assert_eq!(usb_id(bluetooth).as_deref(), Some("046D:B369"));
        assert_eq!(usb_id(r"USB\ROOT_HUB30\4&1"), None);
        assert_eq!(
            part_number(r"HID\VID_0B05&PID_1BA3&MI_02&COL01\7&1"),
            "MI_02 COL01"
        );
        assert_eq!(
            page_and_usage("HID_DEVICE_UP:FF60_U:0061"),
            Some((0xFF60, 0x61))
        );
    }

    #[test]
    fn memory_sticks_are_read() {
        let mut stick = vec![0; 0x1B];
        (stick[0], stick[1], stick[0x0C], stick[0x17], stick[0x1A]) = (17, 0x1B, 8, 1, 2);
        let mut empty = stick.clone();
        empty[0x0C] = 0;
        let texts = b"G.Skill\0F4-3600 \0\0";
        let table = [
            &[1, 4, 0, 0, 0, 0],
            &stick[..],
            texts,
            &empty,
            texts,
            &[127, 4, 0, 0, 0, 0],
        ];
        assert_eq!(memory_sticks(&table.concat()), ["G.Skill F4-3600"]);
        assert!(memory_sticks(&[17, 200, 0]).is_empty());
    }

    /// `cargo test --bin light-finder -- --ignored --nocapture`
    #[test]
    #[ignore = "prints what this PC has"]
    fn this_pc() {
        let start = std::time::Instant::now();
        println!("{}\n{:?}", run().text(), start.elapsed());
    }
}
