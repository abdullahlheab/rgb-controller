use std::time::Duration;

use eframe::egui::{
    self, Align, Button, Color32, Layout, Mesh, Response, RichText, Sense, Stroke, TextFormat, Ui,
    Vec2, ecolor::Hsva, pos2, text::LayoutJob, vec2,
};

use crate::light::{BRIGHTEST, Effect, FASTEST, Light};
use crate::v87::{EFFECTS, Lighting, MAX_SPEED, Presence};
use crate::worker::{Keys, Link, Request, Status, Worker};
use crate::{asus, gpu, msi, scene};

const BACKGROUND: Color32 = Color32::from_rgb(20, 21, 26);
const PANEL: Color32 = Color32::from_rgb(28, 30, 37);
const PICTURE: Color32 = Color32::from_rgb(14, 15, 19);
const CONTROL: Color32 = Color32::from_rgb(42, 45, 55);
pub const MUTED: Color32 = Color32::from_rgb(158, 163, 178);
const GOOD: Color32 = Color32::from_rgb(92, 205, 140);
const BAD: Color32 = Color32::from_rgb(255, 122, 110);
pub const ACCENT: Color32 = Color32::from_rgb(112, 160, 255);

/// The controls in the middle of the window never get narrower than this.
const CONTROLS: f32 = 550.0;

/// The PC may be switched off right after a choice, so it is stored soon.
const SAVE: Duration = Duration::from_secs(2);

const COLOURS: [(&str, Option<u16>); 8] = [
    ("Red", Some(0)),
    ("Orange", Some(30)),
    ("Yellow", Some(60)),
    ("Green", Some(120)),
    ("Cyan", Some(180)),
    ("Blue", Some(240)),
    ("Purple", Some(275)),
    ("Pink", Some(315)),
];
/// The keyboard can't show this one.
const WHITE: (&str, Option<u16>) = ("White", None);

#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    All,
    Keyboard,
    Fans,
    Board,
    Card,
    Asus,
    Samsung,
}

impl Page {
    const ALL: [Self; 7] = [
        Self::All,
        Self::Keyboard,
        Self::Fans,
        Self::Board,
        Self::Card,
        Self::Asus,
        Self::Samsung,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::All => "All lights",
            Self::Keyboard => "Keyboard",
            Self::Fans => "Fans",
            Self::Board => "Motherboard",
            Self::Card => "Graphics card",
            Self::Asus => "ASUS monitor",
            Self::Samsung => "Samsung monitor",
        }
    }
}

pub struct App {
    worker: Worker,
    page: Page,
    chosen: Chosen,
    unsaved: bool,
}

/// The lights the user picked. Those never touched stay `None`, and the app leaves them alone.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Chosen {
    pub keyboard: Option<Lighting>,
    pub fans: Option<Light>,
    pub board: Option<Light>,
    pub card: Option<Light>,
    /// Back of the ASUS monitor.
    pub monitor: Option<Light>,
}

impl Chosen {
    fn load(storage: &dyn eframe::Storage) -> Self {
        Self {
            keyboard: eframe::get_value(storage, "v87"),
            fans: eframe::get_value(storage, "fans"),
            board: eframe::get_value(storage, "board"),
            card: eframe::get_value(storage, "card"),
            monitor: eframe::get_value(storage, "monitor"),
        }
    }

    fn save(&self, storage: &mut dyn eframe::Storage) {
        if let Some(lighting) = &self.keyboard {
            eframe::set_value(storage, "v87", lighting);
        }
        for (key, light) in [
            ("fans", &self.fans),
            ("board", &self.board),
            ("card", &self.card),
            ("monitor", &self.monitor),
        ] {
            if let Some(light) = light {
                eframe::set_value(storage, key, light);
            }
        }
    }

    /// Everything that was picked, for sending it in one go.
    fn request(&self, all: bool) -> Request {
        Request {
            keyboard: self.keyboard.map(|lighting| Keys {
                lighting,
                all,
                save: false,
            }),
            fans: self.fans,
            board: self.board,
            card: self.card,
            monitor: self.monitor,
            logo: None, // the monitor remembers it
        }
    }
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, minimised: bool) -> Self {
        let ctx = cc.egui_ctx.clone();
        if minimised {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
        ctx.set_theme(egui::Theme::Dark);
        ctx.all_styles_mut(|s| {
            s.spacing.item_spacing = vec2(8.0, 8.0);
            s.spacing.button_padding = vec2(12.0, 7.0);
            s.visuals.panel_fill = BACKGROUND;
            s.visuals.widgets.inactive.weak_bg_fill = CONTROL;
            s.visuals.widgets.inactive.bg_fill = CONTROL;
            for font in s.text_styles.values_mut() {
                font.size *= 1.1;
            }
        });
        let worker = Worker::start(move || ctx.request_repaint());
        let chosen = cc.storage.map(Chosen::load).unwrap_or_default();
        worker.send(chosen.request(true));
        Self {
            worker,
            page: Page::All,
            chosen,
            unsaved: false,
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let status = self.worker.status();
        let before = self.chosen;

        egui::Panel::left("devices")
            .exact_size(210.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(PANEL).inner_margin(16))
            .show(ui, |ui| devices(ui, &mut self.page, &status));

        let room = ui.available_width();
        egui::Panel::right("picture")
            .exact_size((room * 0.43).min(room - CONTROLS))
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(PICTURE).inner_margin(16))
            .show(ui, |ui| {
                ui.label(RichText::new("Your setup").strong().size(18.0));
                let hint = "Click a device to change its lights. Effects look similar, not exact.";
                ui.label(RichText::new(hint).color(MUTED).small());
                if let Some(page) = scene::show(ui, self.page, &self.chosen, &status) {
                    self.page = page;
                }
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BACKGROUND).inner_margin(24))
            .show(ui, |ui| match self.page {
                Page::All => self.everything(ui),
                Page::Keyboard => self.keyboard(ui, &status),
                Page::Fans => {
                    let effects = &msi::EFFECTS;
                    let fans = light(
                        ui,
                        "Cooler Master fans",
                        self.chosen.fans,
                        effects,
                        true,
                        &status.board,
                    );
                    if status.board.is_some() {
                        ui.add_space(8.0);
                        let note = "Both fans share one light cable, so they always look the same.";
                        ui.label(RichText::new(note).color(MUTED));
                    }
                    self.send(Request {
                        fans,
                        ..Default::default()
                    });
                }
                Page::Board => {
                    let effects = &msi::EFFECTS;
                    let board = light(
                        ui,
                        "MSI B550 Tomahawk",
                        self.chosen.board,
                        effects,
                        true,
                        &status.board,
                    );
                    self.send(Request {
                        board,
                        ..Default::default()
                    });
                }
                Page::Card => {
                    let effects = &gpu::EFFECTS;
                    let card = light(
                        ui,
                        "iGame RTX 3080 Ti",
                        self.chosen.card,
                        effects,
                        true,
                        &status.card,
                    );
                    self.send(Request {
                        card,
                        ..Default::default()
                    });
                }
                Page::Asus => {
                    let effects = &asus::EFFECTS;
                    let monitor = light(
                        ui,
                        "ASUS XG27AQDMG",
                        self.chosen.monitor,
                        effects,
                        false,
                        &status.monitor,
                    );
                    self.send(Request {
                        monitor,
                        logo: logo(ui, &status),
                        ..Default::default()
                    });
                }
                Page::Samsung => samsung(ui),
            });

        // It is only stored after the window was drawn.
        self.unsaved |= self.chosen != before;
        if self.unsaved {
            ui.request_repaint_after(SAVE + Duration::from_millis(100));
        }
    }

    fn auto_save_interval(&self) -> Duration {
        SAVE
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        self.chosen.save(storage);
        self.unsaved = false;
    }
}

impl App {
    /// Remembers what was picked and passes it on.
    fn send(&mut self, picked: Request) {
        if picked == Request::default() {
            return;
        }
        let chosen = &mut self.chosen;
        chosen.keyboard = picked.keyboard.map(|k| k.lighting).or(chosen.keyboard);
        chosen.fans = picked.fans.or(chosen.fans);
        chosen.board = picked.board.or(chosen.board);
        chosen.card = picked.card.or(chosen.card);
        chosen.monitor = picked.monitor.or(chosen.monitor);
        self.worker.send(picked);
    }

    /// One switch, colour and brightness for all lights.
    fn everything(&mut self, ui: &mut Ui) {
        let mut keys = self.chosen.keyboard.unwrap_or_default();
        let Chosen {
            keyboard,
            fans,
            board,
            card,
            monitor,
        } = self.chosen;
        let mut lights = [fans, board, card, monitor].map(Option::unwrap_or_default);
        let mut hue = keys.solid.filter(|hue| {
            let same = |l: &Light| l.on && l.effect == Effect::Steady && l.hue == Some(*hue);
            keys.on && lights.iter().all(same)
        });
        let mut brightness = lights[0].brightness;
        let mut picked = false;
        let mut logo = None;
        let mut live = false; // the other lights can follow the mouse, the keyboard is too slow
        let mut settled = false;

        let on = [keyboard.map(|l| l.on)]
            .into_iter()
            .chain([fans, board, card, monitor].map(|l| l.map(|l| l.on)))
            .flatten()
            .reduce(|a, b| a || b);
        if let Some(on) = header(ui, "All lights", on) {
            keys.on = on;
            lights.iter_mut().for_each(|l| l.on = on);
            logo = Some(on);
            picked = true;
        }

        section(ui, "One colour");
        let swatch = swatches(ui, &COLOURS, |h| h == hue);
        let bar = hue_bar(ui, &mut hue);
        if let Some(swatch) = swatch {
            hue = swatch;
            picked = true;
        }
        if swatch.is_some() || bar.is_pointer_button_down_on() || released(&bar) {
            keys.on = true;
            keys.solid = hue;
            for l in &mut lights {
                l.on = true;
                l.effect = Effect::Steady;
                l.hue = hue;
            }
            live = true;
            settled |= released(&bar);
        }
        ui.add_space(8.0);

        let slider = brightness_slider(ui, &mut brightness);
        if slider.changed() || slider.drag_stopped() {
            keys.brightness = (f32::from(brightness) * 25.5).round() as u8;
            lights.iter_mut().for_each(|l| l.brightness = brightness);
            live = true;
            settled |= !slider.dragged();
        }
        ui.add_space(8.0);
        let hint = "Pick a device in the list or the picture for its effects, and for white.";
        ui.label(RichText::new(hint).color(MUTED));

        let [fans, board, card, monitor] = lights.map(|l| (picked || live).then_some(l));
        self.send(Request {
            keyboard: (picked || settled).then_some(Keys {
                lighting: keys,
                all: picked,
                save: false,
            }),
            fans,
            board,
            card,
            monitor,
            logo,
        });
    }

    fn keyboard(&mut self, ui: &mut Ui, status: &Status) {
        if status.presence == Presence::Missing {
            notice(
                ui,
                "Keyboard not found",
                "Plug in its wireless receiver, or plug in the cable and set the switch at the top \
                 left to the middle position.",
            );
            ui.add_space(24.0);
            return strip(ui);
        }
        let mut l = self.chosen.keyboard.unwrap_or_default();
        let mut picked = false; // an effect or on/off was clicked
        let mut adjusted = false; // a slider moved

        if let Some(on) = header(ui, "CIDOO V87", self.chosen.keyboard.map(|l| l.on)) {
            l.on = on;
            picked = true;
        }

        section(ui, "One colour");
        if let Some(hue) = swatches(ui, &COLOURS, |h| l.on && l.solid == h) {
            l.solid = hue;
            l.on = true;
            picked = true;
        }
        // The keyboard needs seconds to reach a colour, so wait until the mouse is released.
        let bar = hue_bar(ui, &mut l.solid);
        if released(&bar) {
            l.on = true;
            adjusted = true;
        }
        ui.add_space(8.0);

        section(ui, "Effect");
        let names = EFFECTS.map(|(_, name)| name);
        let selected = EFFECTS
            .iter()
            .position(|(id, _)| l.on && l.solid.is_none() && l.effect == *id);
        if let Some(i) = grid(ui, &names, selected) {
            l.effect = EFFECTS[i].0;
            l.solid = None;
            l.on = true;
            picked = true;
        }
        ui.label(
            RichText::new(
                "Effects use their own colours. Fn + Left or Right changes some of them.",
            )
            .color(MUTED),
        );
        ui.add_space(8.0);

        section(ui, "Brightness and speed");
        let mut percent = (f32::from(l.brightness) / 2.55).round() as u8;
        let slider = row(ui, "Brightness", |ui| {
            ui.spacing_mut().slider_width = ui.available_width() - 68.0;
            ui.add(egui::Slider::new(&mut percent, 0..=100).suffix("%"))
        });
        if slider.changed() {
            l.brightness = (f32::from(percent) * 2.55).round() as u8;
        }
        let slider_held = slider.dragged();
        // Every change moves a solid colour slightly, so only send the final one.
        adjusted |= if l.solid.is_some() {
            slider.drag_stopped() || (slider.changed() && !slider.dragged())
        } else {
            slider.changed()
        };
        let mut speed = l.speed + 1;
        let slider = row(ui, "Speed", |ui| {
            ui.spacing_mut().slider_width = ui.available_width() - 68.0;
            ui.add_enabled(
                l.solid.is_none(),
                egui::Slider::new(&mut speed, 1..=MAX_SPEED + 1),
            )
        });
        if slider.changed() {
            l.speed = speed - 1;
            adjusted = true;
        }
        ui.add_space(8.0);
        strip(ui);
        ui.add_space(12.0);

        let mut save = false;
        ui.horizontal(|ui| {
            let can_save = l.solid.is_none() && !status.asleep;
            let button = Button::new("Save to keyboard").min_size(vec2(150.0, 34.0));
            save = ui
                .add_enabled(can_save, button)
                .on_hover_text("Ask the keyboard to keep these lights after it is unplugged")
                .on_disabled_hover_text(if status.asleep {
                    "The keyboard is asleep or off."
                } else {
                    "The keyboard can't store this colour. The app puts it back when it is open."
                })
                .clicked();
            let note = match status {
                Status { asleep: true, .. } => Some((
                    "The keyboard is asleep or off. It gets these lights once you press a key on it.",
                    MUTED,
                )),
                Status { moving: true, .. } => Some(("Moving to your colour...", MUTED)),
                Status { saved: true, .. } => Some(("Save sent to the keyboard", GOOD)),
                _ => None,
            };
            outcome(ui, &status.keyboard, note);
        });

        if bar.is_pointer_button_down_on() || slider_held {
            self.chosen.keyboard = Some(l); // shown already, sent on release
        }
        if picked || adjusted || save {
            self.send(Request {
                keyboard: Some(Keys {
                    lighting: l,
                    all: picked,
                    save,
                }),
                ..Default::default()
            });
        }
    }
}

/// The page of one device that takes colours directly. If its effects aren't `adjustable`, they have
/// one speed, and those with their own colours also one brightness. Returns what the user picked, if
/// anything.
fn light(
    ui: &mut Ui,
    name: &str,
    chosen: Option<Light>,
    effects: &[Effect],
    adjustable: bool,
    link: &Option<Link>,
) -> Option<Light> {
    let Some(link) = link else {
        notice(
            ui,
            &format!("{name} not found"),
            "This PC doesn't seem to have it.",
        );
        return None;
    };
    let mut l = chosen.unwrap_or_default();
    let shown = |l: &Light| chosen.is_some() && l.on;
    let mut picked = false;

    if let Some(on) = header(ui, name, chosen.map(|l| l.on)) {
        l.on = on;
        picked = true;
    }

    section(ui, "Colour");
    let coloured = shown(&l) && l.effect.takes_colour();
    let mut hue = l.hue.filter(|_| coloured);
    let all: Vec<_> = [WHITE].into_iter().chain(COLOURS).collect();
    let swatch = swatches(ui, &all, |h| coloured && l.hue == h);
    let bar = hue_bar(ui, &mut hue);
    if swatch.is_some() || bar.is_pointer_button_down_on() || released(&bar) {
        l.hue = swatch.unwrap_or(hue);
        l.on = true;
        if !l.effect.takes_colour() {
            l.effect = Effect::Steady;
        }
        picked = true;
    }
    ui.add_space(8.0);

    section(ui, "Effect");
    let names: Vec<_> = effects.iter().map(|e| e.name()).collect();
    let selected = effects.iter().position(|e| shown(&l) && l.effect == *e);
    if let Some(i) = grid(ui, &names, selected) {
        l.effect = effects[i];
        l.on = true;
        picked = true;
    }
    let hint = if l.effect.takes_colour() {
        "Some effects bring their own colours."
    } else {
        "This effect brings its own colours. Picking a colour goes back to Steady."
    };
    ui.label(RichText::new(hint).color(MUTED));
    ui.add_space(8.0);

    section(ui, "Brightness and speed");
    picked |= ui
        .add_enabled_ui(adjustable || l.effect.takes_colour(), |ui| {
            brightness_slider(ui, &mut l.brightness).changed()
        })
        .inner;
    let mut speed = l.speed + 1;
    let slider = row(ui, "Speed", |ui| {
        ui.spacing_mut().slider_width = ui.available_width() - 68.0;
        ui.add_enabled(
            adjustable && l.effect != Effect::Steady,
            egui::Slider::new(&mut speed, 1..=FASTEST + 1),
        )
    });
    if slider.changed() {
        l.speed = speed - 1;
        picked = true;
    }
    ui.add_space(12.0);
    outcome(ui, link, None);
    picked.then_some(l)
}

/// What the list says about a device. It is an error if the app can't tell what its lights do.
pub fn connection(
    page: Page,
    status: &Status,
) -> Result<(&'static str, Color32), (&'static str, Color32)> {
    let found = |link: &Option<Link>| match link {
        Some(Link { error: Some(_), .. }) => Err(("Problem", BAD)),
        Some(_) => Ok(("Connected", GOOD)),
        None => Err(("Not found", MUTED)),
    };
    match page {
        Page::All => Ok(("One colour for everything", MUTED)),
        Page::Keyboard => match status.presence {
            _ if status.keyboard.error.is_some() => Err(("Problem", BAD)),
            Presence::Missing => Err(("Not connected", MUTED)),
            _ if status.asleep => Err(("Asleep or off", MUTED)),
            Presence::Wired(_) => Ok(("Connected", GOOD)),
            Presence::Wireless(_) => Ok(("Wireless", GOOD)),
        },
        Page::Fans | Page::Board => found(&status.board),
        Page::Card => found(&status.card),
        Page::Asus => found(&status.monitor),
        Page::Samsung if status.samsung => Err(("Uses its own menu", MUTED)),
        Page::Samsung => Err(("Not connected", MUTED)),
    }
}

/// The switch for the logo on the front of the ASUS monitor. Returns the new state if it was clicked.
fn logo(ui: &mut Ui, status: &Status) -> Option<bool> {
    let on = status.logo?;
    ui.add_space(16.0);
    let mut picked = None;
    ui.horizontal(|ui| {
        section(ui, "Logo on the front");
        picked = on_off(ui, Some(on));
    });
    let (text, colour) = match &status.logo_error {
        Some(e) => (e.as_str(), BAD),
        None => (
            "The logo under the screen. It is either on or off, and has no colours.",
            MUTED,
        ),
    };
    ui.add(egui::Label::new(RichText::new(text).color(colour)).wrap());
    picked
}

fn samsung(ui: &mut Ui) {
    notice(
        ui,
        "Samsung C27HG70",
        "The PC can't change the light on the back of this monitor. To switch it, open the \
         monitor's own menu with its buttons and look for Arena Lighting.",
    );
}

fn devices(ui: &mut Ui, page: &mut Page, status: &Status) {
    ui.label(RichText::new("Devices").strong().size(18.0));
    ui.add_space(8.0);
    for target in Page::ALL {
        let name = target.name();
        let (state, colour) = connection(target, status).unwrap_or_else(|problem| problem);
        let selected = *page == target;
        let mut text = LayoutJob::default();
        for (part, font, colour) in [
            (name, egui::TextStyle::Body, Color32::WHITE),
            ("\n", egui::TextStyle::Body, Color32::WHITE),
            (state, egui::TextStyle::Small, colour),
        ] {
            text.append(
                part,
                0.0,
                TextFormat::simple(font.resolve(ui.style()), colour),
            );
        }
        let fill = if selected { CONTROL } else { PANEL };
        let button = Button::new(text)
            .fill(fill)
            .selected(selected)
            .min_size(vec2(ui.available_width(), 0.0));
        if ui.add(button).clicked() {
            *page = target;
        }
    }
}

/// The page title with the on/off switch. Returns the new state if it was clicked.
fn header(ui: &mut Ui, name: &str, on: Option<bool>) -> Option<bool> {
    let mut picked = None;
    ui.horizontal(|ui| {
        ui.heading(RichText::new(name).strong());
        picked = on_off(ui, on);
    });
    ui.add_space(8.0);
    picked
}

/// An on/off switch at the right end of the line.
fn on_off(ui: &mut Ui, on: Option<bool>) -> Option<bool> {
    let mut picked = None;
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        for (state, label) in [(false, "Off"), (true, "On")] {
            if choice(ui, on == Some(state), label, vec2(56.0, 32.0)) {
                picked = Some(state);
            }
        }
    });
    picked
}

/// Says whether the last change went through, or `note` if there is something better to say.
fn outcome(ui: &mut Ui, link: &Link, note: Option<(&str, Color32)>) {
    let (text, colour) = match link {
        Link { error: Some(e), .. } => (e.as_str(), BAD),
        _ if note.is_some() => note.unwrap(),
        Link { in_sync: true, .. } => ("Sent", GOOD),
        _ => (
            "Pick something to start. Until then, the lights stay as they are.",
            MUTED,
        ),
    };
    ui.add(egui::Label::new(RichText::new(text).color(colour)).wrap());
}

/// A row of colour buttons. Returns the clicked one.
fn swatches(
    ui: &mut Ui,
    colours: &[(&str, Option<u16>)],
    selected: impl Fn(Option<u16>) -> bool,
) -> Option<Option<u16>> {
    let mut picked = None;
    let gap = ui.spacing().item_spacing.x;
    ui.horizontal(|ui| {
        let count = colours.len() as f32;
        let width = (ui.available_width() - gap * (count - 1.0)) / count;
        for (name, hue) in colours {
            if swatch(ui, selected(*hue), name, *hue, vec2(width, 34.0)) {
                picked = Some(*hue);
            }
        }
    });
    picked
}

/// Rows of buttons. Returns the number of the clicked one.
fn grid(ui: &mut Ui, names: &[&str], selected: Option<usize>) -> Option<usize> {
    const COLUMNS: usize = 5;
    let mut picked = None;
    let gap = ui.spacing().item_spacing.x;
    let width = (ui.available_width() - gap * (COLUMNS - 1) as f32) / COLUMNS as f32;
    egui::Grid::new("effects")
        .spacing([gap, gap])
        .show(ui, |ui| {
            for (i, name) in names.iter().enumerate() {
                if choice(ui, selected == Some(i), name, vec2(width, 34.0)) {
                    picked = Some(i);
                }
                if i % COLUMNS == COLUMNS - 1 {
                    ui.end_row();
                }
            }
        });
    picked
}

fn brightness_slider(ui: &mut Ui, tenths: &mut u8) -> Response {
    let mut percent = *tenths * 10;
    let response = row(ui, "Brightness", |ui| {
        ui.spacing_mut().slider_width = ui.available_width() - 68.0;
        let range = 10..=BRIGHTEST * 10;
        let slider = egui::Slider::new(&mut percent, range).step_by(10.0);
        ui.add(slider.suffix("%"))
    });
    *tenths = percent / 10;
    response
}

/// True when the mouse lets go of a bar.
fn released(bar: &Response) -> bool {
    bar.clicked() || bar.drag_stopped()
}

fn notice(ui: &mut Ui, title: &str, text: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() * 0.35);
        ui.heading(title);
        ui.set_max_width(420.0);
        ui.label(RichText::new(text).color(MUTED));
    });
}

/// The strip above the arrow keys (the manual's "LOGO LED") has its own controls on the keyboard
/// and no known command from the PC.
fn strip(ui: &mut Ui) {
    section(ui, "Strip above the arrow keys");
    ui.label(
        RichText::new(
            "The app can't change this strip. On the keyboard, hold Fn and press Page Up for the effect or Page Down for the colour (not the arrow keys).",
        )
        .color(MUTED),
    );
}

fn section(ui: &mut Ui, title: &str) {
    ui.label(RichText::new(title).strong());
}

fn row(ui: &mut Ui, label: &str, control: impl FnOnce(&mut Ui) -> Response) -> Response {
    ui.horizontal(|ui| {
        let left = Layout::left_to_right(Align::Center);
        ui.allocate_ui_with_layout(vec2(84.0, 24.0), left, |ui| {
            ui.set_min_width(84.0);
            ui.label(RichText::new(label).color(MUTED));
        });
        control(ui)
    })
    .inner
}

fn choice(ui: &mut Ui, selected: bool, label: &str, size: Vec2) -> bool {
    let mut text = RichText::new(label);
    let mut fill = CONTROL;
    if selected {
        fill = ACCENT;
        text = text.color(Color32::BLACK);
    }
    ui.scope(|ui| {
        ui.spacing_mut().button_padding.x = 2.0; // the size is fixed, so leave the room to the text
        ui.add_sized(size, Button::new(text).fill(fill).selected(selected))
    })
    .inner
    .clicked()
}

fn pure(hue: u16) -> Color32 {
    Hsva::new(f32::from(hue) / 360.0, 1.0, 1.0, 1.0).into()
}

fn swatch(ui: &mut Ui, selected: bool, label: &str, hue: Option<u16>, size: Vec2) -> bool {
    let dark = hue.is_some_and(|h| (210..=290).contains(&h));
    let text = if dark { Color32::WHITE } else { Color32::BLACK };
    let outline = if selected {
        Stroke::new(
            3.0,
            if hue.is_some() {
                Color32::WHITE
            } else {
                ACCENT
            },
        )
    } else {
        Stroke::NONE
    };
    ui.scope(|ui| {
        ui.spacing_mut().button_padding.x = 2.0;
        let button = Button::new(RichText::new(label).color(text))
            .fill(hue.map_or(Color32::WHITE, pure))
            .stroke(outline)
            .selected(selected);
        ui.add_sized(size, button)
    })
    .inner
    .clicked()
}

/// A strip with every hue. Dragging changes `hue` at once; the caller decides when to send it.
fn hue_bar(ui: &mut Ui, hue: &mut Option<u16>) -> Response {
    let size = vec2(ui.available_width(), 28.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let bar = rect.shrink2(vec2(6.0, 4.0));
    if let Some(pointer) = response.interact_pointer_pos() {
        let part = ((pointer.x - bar.left()) / bar.width()).clamp(0.0, 1.0);
        *hue = Some((part * 359.0).round() as u16);
    }

    let mut mesh = Mesh::default();
    for step in 0..=36 {
        let x = bar.left() + bar.width() * step as f32 / 36.0;
        let colour = pure((step * 10).min(359) as u16);
        mesh.colored_vertex(pos2(x, bar.top()), colour);
        mesh.colored_vertex(pos2(x, bar.bottom()), colour);
        if step > 0 {
            let i = step * 2;
            mesh.add_triangle(i - 2, i - 1, i);
            mesh.add_triangle(i - 1, i, i + 1);
        }
    }
    ui.painter().add(mesh);
    if let Some(hue) = *hue {
        let x = bar.left() + bar.width() * f32::from(hue) / 359.0;
        let centre = pos2(x, bar.center().y);
        let outline = Stroke::new(3.0, Color32::WHITE);
        ui.painter().circle(centre, 11.0, pure(hue), outline);
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect};

    #[test]
    fn dragging_the_hue_bar_previews_at_once_and_finishes_on_release() {
        let ctx = egui::Context::default();
        let mut hue = None;
        // One frame with a 372 point wide bar, which leaves 360 points for the hues.
        let mut frame = |events: Vec<Event>| {
            let mut finished = false;
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(372.0, 100.0))),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                let bar = hue_bar(ui, &mut hue);
                finished = bar.clicked() || bar.drag_stopped();
            });
            output.textures_delta.clear(); // nothing is drawn here, and egui insists
            (hue, finished)
        };
        let moved = |x: f32| Event::PointerMoved(pos2(x, 14.0));
        let button = |x: f32, pressed| Event::PointerButton {
            pos: pos2(x, 14.0),
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        assert_eq!(frame(vec![]), (None, false));
        assert_eq!(frame(vec![moved(6.0)]), (None, false));
        assert_eq!(frame(vec![button(6.0, true)]), (Some(0), false));
        assert_eq!(frame(vec![moved(186.0)]), (Some(180), false));
        assert_eq!(frame(vec![moved(900.0)]), (Some(359), false));
        assert_eq!(frame(vec![moved(186.0)]), (Some(180), false));
        assert_eq!(frame(vec![button(186.0, false)]), (Some(180), true));
        assert_eq!(frame(vec![]), (Some(180), false));
    }
}
