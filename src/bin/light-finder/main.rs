//! Lists everything in a PC that could have lights and puts it in a file to send on, so that support
//! for it can be added to RGB Controller. It never sends anything to a device.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod scan;

use std::fmt::Write as _;
use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::mpsc::{Receiver, channel};
use std::{fs, process::Command, slice, thread};

use eframe::egui::{self, Color32, RichText, ScrollArea, TextEdit, Ui, vec2};
use windows_sys::Win32::{
    System::Com::CoTaskMemFree,
    UI::Shell::{FOLDERID_Desktop, SHGetKnownFolderPath},
};

use scan::{Device, Report};

const BACKGROUND: Color32 = Color32::from_rgb(20, 21, 26);
const PANEL: Color32 = Color32::from_rgb(28, 30, 37);
const CONTROL: Color32 = Color32::from_rgb(42, 45, 55);
const MUTED: Color32 = Color32::from_rgb(160, 165, 180);
const ACCENT: Color32 = Color32::from_rgb(112, 160, 255);

const FILE: &str = "Lights report.txt";
/// What no scan can find out, with a hint for the answer.
const QUESTIONS: [(&str, &str); 5] = [
    ("What is your case called?", "Brand and model, if you know"),
    (
        "What does the case remote change?",
        "Which lights, and anything written on the remote",
    ),
    (
        "What is your keyboard called?",
        "Often on a sticker underneath",
    ),
    (
        "What would you like on the keyboard's screen?",
        "A picture, the time, temperatures...",
    ),
    (
        "What else lights up?",
        "Fans, cooler, strips, mouse, headset...",
    ),
];

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([900.0, 640.0])
            .with_min_inner_size([760.0, 560.0])
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/icon.png"))
                    .expect("the logo is a valid picture"),
            ),
        persist_window: false,
        ..Default::default()
    };
    eframe::run_native(
        "Light Finder",
        options,
        Box::new(|cc| Ok(Box::new(Finder::new(&cc.egui_ctx)))),
    )
}

struct Finder {
    scan: Receiver<Report>,
    report: Option<Report>,
    answers: [String; QUESTIONS.len()],
    /// What the last button did.
    done: String,
}

impl Finder {
    fn new(ctx: &egui::Context) -> Self {
        ctx.set_theme(egui::Theme::Dark);
        ctx.all_styles_mut(|s| {
            s.spacing.item_spacing = vec2(8.0, 8.0);
            s.spacing.button_padding = vec2(14.0, 8.0);
            s.visuals.widgets.inactive.weak_bg_fill = CONTROL;
            for font in s.text_styles.values_mut() {
                font.size *= 1.1;
            }
        });
        let (found, scan) = channel();
        let ctx = ctx.clone();
        thread::spawn(move || {
            // Fails only if the window was closed in the meantime.
            _ = found.send(scan::run());
            ctx.request_repaint();
        });
        Self {
            scan,
            report: None,
            answers: Default::default(),
            done: String::new(),
        }
    }

    fn text(&self, report: &Report) -> String {
        let mut text = report.text();
        text.push_str("\nANSWERS\n");
        for ((question, _), answer) in QUESTIONS.iter().zip(&self.answers) {
            _ = writeln!(text, "  {question} {}", answer.trim());
        }
        text
    }

    fn questions(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("What a scan can't see").strong().size(18.0));
        ui.label(RichText::new("Skip any you don't know.").color(MUTED));
        for ((question, hint), answer) in QUESTIONS.iter().zip(&mut self.answers) {
            ui.add_space(4.0);
            let label = ui.label(*question);
            let field = TextEdit::singleline(answer)
                .hint_text(*hint)
                .margin(vec2(8.0, 7.0))
                .desired_width(f32::INFINITY);
            ui.add(field).labelled_by(label.id);
        }
    }

    fn buttons(&mut self, ui: &mut Ui) {
        let Some(report) = &self.report else { return };
        let save = RichText::new("Save the report").color(BACKGROUND).strong();
        if ui.add(egui::Button::new(save).fill(ACCENT)).clicked() {
            self.done = match save_to_desktop(&self.text(report)) {
                Ok(()) => format!(
                    "Saved on your desktop as \"{FILE}\". Send that file to whoever gave you this."
                ),
                Err(e) => format!("It could not be saved ({e}). Use \"Copy it instead\"."),
            };
        }
        if ui.button("Copy it instead").clicked() {
            ui.copy_text(self.text(report));
            self.done = "Copied. Paste it into a message to whoever gave you this.".into();
        }
        ui.label(&self.done);
    }
}

impl eframe::App for Finder {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        if let Ok(report) = self.scan.try_recv() {
            self.report = Some(report);
        }
        let frame = |fill| egui::Frame::new().fill(fill).inner_margin(20);

        egui::Panel::top("title")
            .show_separator_line(false)
            .frame(frame(BACKGROUND))
            .show(ui, |ui| {
                ui.heading(RichText::new("Light Finder").strong());
                ui.label(
                    "Finds everything in this PC that could have lights. It only looks: your lights \
                     and settings stay as they are, and nothing is sent anywhere.",
                );
            });
        egui::Panel::bottom("buttons")
            .show_separator_line(false)
            .frame(frame(BACKGROUND))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| self.buttons(ui));
            });
        egui::Panel::right("questions")
            .exact_size(ui.available_width() * 0.5)
            .resizable(false)
            .show_separator_line(false)
            .frame(frame(PANEL))
            .show(ui, |ui| {
                ScrollArea::vertical().show(ui, |ui| self.questions(ui));
            });
        egui::CentralPanel::default()
            .frame(frame(PANEL))
            .show(ui, |ui| match &self.report {
                Some(report) => {
                    ScrollArea::vertical()
                        .auto_shrink(false)
                        .show(ui, |ui| findings(ui, report));
                }
                None => {
                    ui.label("Looking...");
                }
            });
    }
}

fn findings(ui: &mut Ui, report: &Report) {
    let (lights, others): (Vec<_>, Vec<_>) =
        report.devices.iter().partition(|d| d.could_have_lights());
    ui.label(RichText::new("Could have lights").strong().size(18.0));
    for device in lights {
        row(ui, &device.name, &about(device));
    }
    ui.add_space(8.0);
    ui.label(RichText::new("Inside the PC").strong().size(18.0));
    for (kind, name) in &report.parts {
        // What is in brackets only matters in the file.
        row(ui, name.split(" (").next().unwrap_or(name), kind);
    }
    ui.add_space(8.0);
    ui.collapsing(format!("{} other devices", others.len()), |ui| {
        for device in others {
            row(ui, &device.name, &about(device));
        }
    });
}

fn about(device: &Device) -> String {
    let maker = device.maker().unwrap_or("Maker unknown");
    let maker = maker.trim_end_matches('?');
    if device.works_with_windows() {
        format!("{maker}, works with Windows' own light settings")
    } else {
        maker.to_owned()
    }
}

fn row(ui: &mut Ui, name: &str, about: &str) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        ui.label(RichText::new(name).strong());
        ui.label(RichText::new(about).color(MUTED).small());
    });
}

/// Saves the report and shows it in its folder.
fn save_to_desktop(text: &str) -> Result<(), String> {
    let path = desktop().ok_or("no desktop folder")?.join(FILE);
    fs::write(&path, text.replace('\n', "\r\n")).map_err(|e| e.to_string())?;
    // It doesn't matter if this fails, as the window says where the file is.
    _ = Command::new("explorer").arg("/select,").arg(&path).spawn();
    Ok(())
}

/// Asks Windows, because OneDrive often moves this folder.
fn desktop() -> Option<PathBuf> {
    let mut path = null_mut();
    // SAFETY: on success, Windows gives a text that ends with a zero and that has to be freed.
    unsafe {
        let result = SHGetKnownFolderPath(&FOLDERID_Desktop, 0, null_mut(), &mut path);
        let folder = (result >= 0).then(|| {
            let length = (0..).take_while(|i| *path.add(*i) != 0).count();
            String::from_utf16_lossy(slice::from_raw_parts(path, length)).into()
        });
        CoTaskMemFree(path.cast());
        folder
    }
}
