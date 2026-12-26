//! Just enough Windows HID to find one device and exchange reports with it.
//!
//! The `hidapi` crate reads the name of every HID device before it opens one, and a device on this
//! PC takes 10 seconds to not answer that. Here, only the device that is wanted is ever opened.

use std::io::Error;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_Interface_List_SizeW,
    CM_Get_Device_Interface_ListW, CR_SUCCESS,
};
use windows_sys::Win32::Devices::HumanInterfaceDevice::{
    HidD_GetFeature, HidD_GetHidGuid, HidD_GetProductString, HidD_SetFeature,
};
use windows_sys::Win32::Foundation::{
    ERROR_IO_PENDING, ERROR_OPERATION_ABORTED, GENERIC_READ, GENERIC_WRITE, GetLastError, HANDLE,
    INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, ReadFile,
    WriteFile,
};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows_sys::core::GUID;

/// Lower-case paths of all connected HID interfaces. The vendor, product and interface numbers are
/// part of the path, so nothing has to be opened to recognise a device.
pub fn paths() -> Vec<String> {
    let mut guid = GUID::from_u128(0);
    let flags = CM_GET_DEVICE_INTERFACE_LIST_PRESENT;
    let mut list: Vec<u16>;
    // SAFETY: `list` is as long as the length passed with it.
    unsafe {
        HidD_GetHidGuid(&mut guid);
        let mut len = 0;
        if CM_Get_Device_Interface_List_SizeW(&mut len, &guid, null(), flags) != CR_SUCCESS {
            return Vec::new();
        }
        list = vec![0; len as usize];
        if CM_Get_Device_Interface_ListW(&guid, null(), list.as_mut_ptr(), len, flags) != CR_SUCCESS
        {
            return Vec::new(); // the list grew in between; the next scan picks it up
        }
    }
    list.split(|c| *c == 0)
        .filter(|p| !p.is_empty())
        .map(|p| String::from_utf16_lossy(p).to_lowercase())
        .collect()
}

pub struct Device(OwnedHandle);

impl Device {
    pub fn open(path: &str) -> Result<Self, String> {
        let path: Vec<u16> = path.encode_utf16().chain([0]).collect();
        // SAFETY: `path` is null-terminated and the new handle is owned by nobody else.
        unsafe {
            let handle = CreateFileW(
                path.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                null(),
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED,
                null_mut(),
            );
            if handle == INVALID_HANDLE_VALUE {
                return Err(last_error());
            }
            Ok(Self(OwnedHandle::from_raw_handle(handle)))
        }
    }

    pub fn product(&self) -> Result<String, String> {
        let mut name = [0u16; 127];
        // SAFETY: the size is that of `name`, in bytes.
        let ok = unsafe {
            HidD_GetProductString(
                self.raw(),
                name.as_mut_ptr().cast(),
                size_of_val(&name) as u32,
            )
        };
        if !ok {
            return Err(last_error());
        }
        let end = name.iter().position(|c| *c == 0).unwrap_or(name.len());
        Ok(String::from_utf16_lossy(&name[..end]).trim().to_owned())
    }

    /// Byte 0 of `report` is the number of the report to fetch.
    pub fn get_feature(&self, report: &mut [u8]) -> Result<(), String> {
        // SAFETY: the size is that of `report`.
        let ok =
            unsafe { HidD_GetFeature(self.raw(), report.as_mut_ptr().cast(), report.len() as u32) };
        if ok { Ok(()) } else { Err(last_error()) }
    }

    pub fn set_feature(&self, report: &[u8]) -> Result<(), String> {
        // SAFETY: the size is that of `report`, which is only read.
        let ok =
            unsafe { HidD_SetFeature(self.raw(), report.as_ptr().cast(), report.len() as u32) };
        if ok { Ok(()) } else { Err(last_error()) }
    }

    pub fn write(&self, report: &[u8], timeout_ms: u32) -> Result<(), String> {
        // SAFETY: `transfer` keeps `report` borrowed until the write is over.
        let sent = self.transfer(timeout_ms, |handle, io| unsafe {
            WriteFile(handle, report.as_ptr(), report.len() as u32, null_mut(), io)
        })?;
        if sent {
            Ok(())
        } else {
            Err("the device did not accept the command in time".into())
        }
    }

    /// Returns false if no report arrived in time.
    pub fn read(&self, report: &mut [u8], timeout_ms: u32) -> Result<bool, String> {
        // SAFETY: `transfer` keeps `report` borrowed until the read is over.
        self.transfer(timeout_ms, |handle, io| unsafe {
            ReadFile(
                handle,
                report.as_mut_ptr(),
                report.len() as u32,
                null_mut(),
                io,
            )
        })
    }

    fn raw(&self) -> HANDLE {
        self.0.as_raw_handle()
    }

    /// Runs one overlapped read or write, cancelling it at the timeout. Windows is always finished
    /// with the buffer and with `io` when this returns.
    fn transfer(
        &self,
        timeout_ms: u32,
        start: impl FnOnce(HANDLE, *mut OVERLAPPED) -> i32,
    ) -> Result<bool, String> {
        // SAFETY: `event` and `io` outlive the operation, because every path that started one waits
        // for it in GetOverlappedResult.
        unsafe {
            let event = CreateEventW(null(), 1, 0, null());
            if event.is_null() {
                return Err(last_error());
            }
            let event = OwnedHandle::from_raw_handle(event);
            let mut io = OVERLAPPED {
                hEvent: event.as_raw_handle(),
                ..Default::default()
            };

            if start(self.raw(), &mut io) == 0 {
                if GetLastError() != ERROR_IO_PENDING {
                    return Err(last_error());
                }
                if WaitForSingleObject(io.hEvent, timeout_ms) != WAIT_OBJECT_0 {
                    CancelIoEx(self.raw(), &io);
                }
            }
            let mut transferred = 0;
            if GetOverlappedResult(self.raw(), &io, &mut transferred, 1) != 0 {
                Ok(true)
            } else if GetLastError() == ERROR_OPERATION_ABORTED {
                Ok(false)
            } else {
                Err(last_error())
            }
        }
    }
}

fn last_error() -> String {
    Error::last_os_error().to_string()
}
