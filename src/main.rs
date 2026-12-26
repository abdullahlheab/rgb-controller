#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod asus;
mod display;
mod gpu;
mod hid;
mod light;
mod msi;
mod patterns;
mod scene;
mod v87;
mod worker;

use std::ptr::null;

use eframe::egui;
use windows_sys::{
    Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HWND},
        System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
        UI::WindowsAndMessaging::{
            FindWindowW, GetSystemMetrics, ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_DEFAULTCOLOR,
            LoadImageW, SM_CXICON, SM_CXSMICON, SW_RESTORE, SendMessageW, SetForegroundWindow,
            ShowWindow, WM_SETICON,
        },
    },
    core::w,
};

fn main() -> eframe::Result {
    if already_open() {
        return Ok(());
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1320.0, 740.0])
            .with_min_inner_size([1120.0, 690.0])
            // No logo from eframe: it would shrink one picture, and only once the window is in
            // front. `show_logo` uses the sizes in the program file.
            .with_icon(egui::IconData::default()),
        // Closed while minimised, the app would come back as a window of no size.
        persist_window: false,
        ..Default::default()
    };
    // The shortcut that Windows opens at sign-in passes this.
    let minimised = std::env::args().any(|a| a == "--minimized");
    eframe::run_native(
        "RGB Controller",
        options,
        Box::new(move |cc| {
            show_logo();
            Ok(Box::new(app::App::new(cc, minimised)))
        }),
    )
}

/// The app's window, also when another copy of the app owns it. Null if there is none.
fn window() -> HWND {
    // SAFETY: the strings are static. The class is the one winit gives every window.
    unsafe { FindWindowW(w!("Window Class"), w!("RGB Controller")) }
}

/// Puts the logo on the window's corner and its taskbar button.
fn show_logo() {
    for (kind, metric) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)] {
        // SAFETY: the number 1 names the logo that `build.rs` puts in this program, and the window
        // keeps the logo until the process ends.
        unsafe {
            let size = GetSystemMetrics(metric);
            let name = std::ptr::without_provenance(1);
            let logo = LoadImageW(
                GetModuleHandleW(null()),
                name,
                IMAGE_ICON,
                size,
                size,
                LR_DEFAULTCOLOR,
            );
            if !logo.is_null() {
                SendMessageW(window(), WM_SETICON, kind as usize, logo as isize);
            }
        }
    }
}

/// Windows starts the app minimised, so it is easily opened a second time. Two copies would fight
/// over the lights and the saved settings, so this shows the first one instead.
fn already_open() -> bool {
    // SAFETY: the strings are static, and the handle is kept until the process ends.
    unsafe {
        CreateMutexW(null(), 0, w!("Local\\RGB Controller"));
        if GetLastError() != ERROR_ALREADY_EXISTS {
            return false;
        }
        let window = window();
        if !window.is_null() {
            ShowWindow(window, SW_RESTORE);
            SetForegroundWindow(window);
        }
        true
    }
}
