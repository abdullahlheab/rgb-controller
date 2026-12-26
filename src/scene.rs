//! The picture of all devices with their lights. Clicking one opens its page.

use std::f32::consts::TAU;

use eframe::egui::{
    Align2, Color32, CursorIcon, FontId, Id, Mesh, Painter, Pos2, Rect, Rgba, Role, Sense, Shape,
    Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2,
};

use crate::app::{ACCENT, Chosen, MUTED, Page, connection};
use crate::light::{BRIGHTEST, Light};
use crate::patterns::{self, DARK, KEYS, KEYS_HIGH, KEYS_WIDE};
use crate::v87::{EFFECTS, Lighting};
use crate::worker::Status;

/// The picture is drawn at this size and then scaled to fit.
const SIZE: Vec2 = vec2(448.0, 640.0);
const FRAME: std::time::Duration = std::time::Duration::from_millis(33);

const SAMSUNG: Rect = area(12.0, 26.0, 180.0, 101.0);
const ASUS: Rect = area(236.0, 26.0, 180.0, 101.0);
const CASE: Rect = area(12.0, 172.0, 424.0, 240.0);
const BOARD: Rect = area(32.0, 188.0, 200.0, 208.0);
const CARD: Rect = area(32.0, 300.0, 272.0, 38.0);
const FANS: Rect = area(321.0, 190.0, 98.0, 204.0);
const KEYBOARD: Rect = area(8.0, 456.0, 432.0, 148.0);
/// The names under the case and the keyboard, as left edge, top edge and width.
const BOARD_NAME: Rect = area(12.0, 418.0, 141.0, 28.0);
const CARD_NAME: Rect = area(153.0, 418.0, 142.0, 28.0);
const FANS_NAME: Rect = area(295.0, 418.0, 141.0, 28.0);
const KEYBOARD_NAME: Rect = area(8.0, 609.0, 432.0, 28.0);

const KEY: f32 = 19.8;
const FAN: f32 = 49.0;
const FAN_LIGHTS: usize = 8;
const BOARD_LIGHTS: usize = 4;
const BACK_LIGHTS: usize = 3;

const fn area(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect {
        min: pos2(x, y),
        max: pos2(x + width, y + height),
    }
}

/// Draws the picture in the room that is left. Returns the page of the device that was clicked.
pub fn show(ui: &mut Ui, page: Page, chosen: &Chosen, status: &Status) -> Option<Page> {
    let (room, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
    let scale = (room.width() / SIZE.x).min(room.height() / SIZE.y);
    let picture = Rect::from_center_size(room.center(), SIZE * scale);
    let canvas = Canvas {
        painter: ui.painter().clone(),
        origin: picture.min,
        scale,
    };
    let time = ui.input(|i| i.time);

    // Lights are only drawn lit if the app knows that they are.
    let works = |page| connection(page, status).is_ok();
    let lit = |page, light: Option<Light>| light.filter(|_| works(page));
    let fans = lit(Page::Fans, chosen.fans);
    let board = lit(Page::Board, chosen.board);
    let card = lit(Page::Card, chosen.card);
    let back = lit(Page::Asus, chosen.monitor).map(|light| Light {
        // The monitor has one speed, and one brightness for effects with their own colours.
        brightness: if light.effect.takes_colour() {
            light.brightness
        } else {
            BRIGHTEST
        },
        speed: 1,
        ..light
    });
    let keys = chosen.keyboard.filter(|_| works(Page::Keyboard));
    if [fans, board, card, back]
        .iter()
        .flatten()
        .any(patterns::moves)
        || keys.iter().any(patterns::keys_move)
    {
        ui.ctx().request_repaint_after(FRAME);
    }

    let mut clicked = None;
    let mut device = |page_of: Page, areas: &[Rect]| {
        let (state, _) = state(page_of, chosen, status);
        let mut hovered = false;
        for (i, area) in areas.iter().enumerate() {
            let id = Id::unique(("picture", page_of.name(), i));
            let response = ui
                .interact(canvas.area(*area), id, Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            response.widget_info(|| {
                let label = format!("{} in the picture, {state}", page_of.name());
                WidgetInfo::selected(Role::Button, true, page == page_of, label)
            });
            hovered |= response.hovered();
            if response.clicked() {
                clicked = Some(page_of);
            }
        }
        if page == page_of {
            Some(ACCENT)
        } else if hovered {
            Some(Color32::from_white_alpha(70))
        } else {
            None
        }
    };
    // The card goes after the motherboard, because it lies on top of it.
    let samsung_frame = device(Page::Samsung, &[monitor_area(SAMSUNG)]);
    let asus_frame = device(Page::Asus, &[monitor_area(ASUS)]);
    let board_frame = device(Page::Board, &[BOARD.expand(4.0), BOARD_NAME]);
    let card_frame = device(Page::Card, &[CARD.expand(5.0), CARD_NAME]);
    let fans_frame = device(Page::Fans, &[FANS.expand(4.0), FANS_NAME]);
    let keyboard_frame = device(Page::Keyboard, &[KEYBOARD, KEYBOARD_NAME]);

    canvas.monitor(SAMSUNG, None, None);
    let zones = |i| back.map_or(DARK, |l| patterns::led(&l, i, BACK_LIGHTS, time));
    canvas.monitor(ASUS, Some(&zones), status.logo);
    let text = SAMSUNG.center_top() + vec2(0.0, 30.0);
    canvas.name(text, Page::Samsung, state(Page::Samsung, chosen, status));
    let text = ASUS.center_top() + vec2(0.0, 24.0);
    let (back, colour) = state(Page::Asus, chosen, status);
    if works(Page::Asus) {
        let back = format!("Back lights: {}", back.to_lowercase());
        canvas.name(text, Page::Asus, (&back, colour));
    } else {
        canvas.name(text, Page::Asus, (back, colour));
    }
    canvas.logo_state(text, status.logo);
    canvas.frame(monitor_area(SAMSUNG), samsung_frame);
    canvas.frame(monitor_area(ASUS), asus_frame);

    canvas.case(
        &|i| board.map_or(DARK, |l| patterns::led(&l, i, BOARD_LIGHTS, time)),
        card.map_or(DARK, |l| patterns::led(&l, 0, 1, time)),
        &|i| fans.map_or(DARK, |l| patterns::led(&l, i, FAN_LIGHTS, time)),
        board_frame,
    );
    canvas.frame(CARD.expand(5.0), card_frame);
    canvas.frame(FANS.expand(4.0), fans_frame);

    canvas.keyboard(keys.as_ref(), time);
    canvas.frame(KEYBOARD.expand(3.0), keyboard_frame);

    for (area, page) in [
        (BOARD_NAME, Page::Board),
        (CARD_NAME, Page::Card),
        (FANS_NAME, Page::Fans),
        (KEYBOARD_NAME, Page::Keyboard),
    ] {
        canvas.name(area.center_top(), page, state(page, chosen, status));
    }
    clicked
}

/// The screen with its foot.
fn monitor_area(screen: Rect) -> Rect {
    Rect::from_min_max(screen.min - vec2(6.0, 6.0), screen.max + vec2(6.0, 36.0))
}

/// What to write under a device: what its lights do, or why the app can't tell.
fn state(page: Page, chosen: &Chosen, status: &Status) -> (&'static str, Color32) {
    if let Err(problem) = connection(page, status) {
        return problem;
    }
    let light = |light: Option<Light>| match light {
        None => "Not chosen yet",
        Some(Light { on: false, .. }) => "Off",
        Some(light) => light.effect.name(),
    };
    let text = match page {
        Page::Fans => light(chosen.fans),
        Page::Board => light(chosen.board),
        Page::Card => light(chosen.card),
        Page::Asus => light(chosen.monitor),
        Page::Keyboard => match chosen.keyboard {
            None => "Not chosen yet",
            Some(Lighting { on: false, .. }) => "Off",
            Some(Lighting { solid: Some(_), .. }) => "One colour",
            Some(Lighting { effect, .. }) => EFFECTS
                .iter()
                .find(|(id, _)| *id == effect)
                .map_or("On", |(_, name)| name),
        },
        Page::All | Page::Samsung => "",
    };
    (text, MUTED)
}

/// Paints in the picture's own units.
struct Canvas {
    painter: Painter,
    origin: Pos2,
    scale: f32,
}

const fn grey(level: u8) -> Color32 {
    // A little blue, like the rest of the window.
    Color32::from_rgb(level, level + level / 16, level + level / 5)
}

impl Canvas {
    fn at(&self, p: Pos2) -> Pos2 {
        self.origin + p.to_vec2() * self.scale
    }

    fn area(&self, area: Rect) -> Rect {
        Rect::from_min_max(self.at(area.min), self.at(area.max))
    }

    fn fill(&self, area: Rect, round: f32, colour: impl Into<Color32>) {
        self.painter
            .rect_filled(self.area(area), round * self.scale, colour);
    }

    fn outline(&self, area: Rect, round: f32, width: f32, colour: Color32) {
        let stroke = Stroke::new(width * self.scale, colour);
        let kind = StrokeKind::Inside;
        self.painter
            .rect_stroke(self.area(area), round * self.scale, stroke, kind);
    }

    /// Marks the device that is selected or under the mouse.
    fn frame(&self, area: Rect, colour: Option<Color32>) {
        if let Some(colour) = colour {
            self.outline(area, 8.0, 1.6, colour);
        }
    }

    fn polygon(&self, points: &[(f32, f32)], colour: Color32) {
        let points = points.iter().map(|(x, y)| self.at(pos2(*x, *y))).collect();
        self.painter
            .add(Shape::convex_polygon(points, colour, Stroke::NONE));
    }

    fn line(&self, a: Pos2, b: Pos2, width: f32, colour: Color32) {
        let stroke = Stroke::new(width * self.scale, colour);
        self.painter.line_segment([self.at(a), self.at(b)], stroke);
    }

    fn disc(&self, middle: Pos2, radius: f32, colour: Color32) {
        self.painter
            .circle_filled(self.at(middle), radius * self.scale, colour);
    }

    /// Text has to stay readable when the picture is small.
    fn letters(&self) -> f32 {
        self.scale.max(0.9)
    }

    /// The name of a device with its state below, centred under `top`.
    fn name(&self, top: Pos2, page: Page, (state, colour): (&str, Color32)) {
        self.line_of_text(top, 0, Color32::WHITE, page.name());
        self.line_of_text(top, 1, colour, state);
    }

    fn line_of_text(&self, top: Pos2, line: u8, colour: Color32, text: &str) {
        let at = self.at(top) + vec2(0.0, f32::from(line) * 14.5 * self.letters());
        let size = if line == 0 { 12.0 } else { 11.0 };
        let font = FontId::proportional(size * self.letters());
        self.painter
            .text(at, Align2::CENTER_TOP, text, font, colour);
    }

    /// Light that shines from an area and fades over the distance `reach`. `light` gives its colour
    /// at each point of the area's edge.
    fn glow(&self, area: Rect, round: f32, reach: f32, light: impl Fn(Pos2) -> Rgba) {
        const RINGS: u32 = 8;
        const CORNER: u32 = 6;
        const SIDE: u32 = 6;
        let inner = area.shrink(round);
        let corners = [
            inner.right_bottom(),
            inner.left_bottom(),
            inner.left_top(),
            inner.right_top(),
        ];
        // Points around the area, each with the direction away from it.
        let mut edge: Vec<(Pos2, Vec2)> = Vec::new();
        for (i, corner) in corners.iter().enumerate() {
            let quarter = i as f32 * TAU / 4.0;
            for step in 0..=CORNER {
                let away = Vec2::angled(quarter + TAU / 4.0 * step as f32 / CORNER as f32);
                edge.push((*corner + away * round, away));
            }
            let (from, away) = edge[edge.len() - 1];
            let to = corners[(i + 1) % 4] + away * round;
            for step in 1..SIDE {
                edge.push((from.lerp(to, step as f32 / SIDE as f32), away));
            }
        }

        let colours: Vec<Rgba> = edge.iter().map(|(point, _)| light(*point)).collect();
        let total = colours.iter().fold(DARK, |sum, colour| sum + *colour);
        let middle = total * (1.0 / edge.len() as f32);

        let mut mesh = Mesh::default();
        mesh.colored_vertex(self.at(area.center()), middle.into());
        let around = edge.len() as u32;
        for ring in 0..=RINGS {
            let far = ring as f32 / RINGS as f32;
            let fade = (1.0 - far).powi(3);
            for ((point, away), colour) in edge.iter().zip(&colours) {
                let colour = *colour * fade;
                mesh.colored_vertex(self.at(*point + *away * (far * reach)), colour.into());
            }
        }
        for i in 0..around {
            let next = (i + 1) % around;
            mesh.add_triangle(0, 1 + i, 1 + next);
            for ring in 0..RINGS {
                let (a, b) = (1 + ring * around, 1 + (ring + 1) * around);
                mesh.add_triangle(a + i, b + i, a + next);
                mesh.add_triangle(b + i, b + next, a + next);
            }
        }
        self.painter.add(mesh);
    }

    /// `back` are the lights behind the monitor, `logo` is the one on its front.
    fn monitor(&self, screen: Rect, back: Option<&dyn Fn(usize) -> Rgba>, logo: Option<bool>) {
        let body = Rect::from_min_max(screen.min - vec2(3.0, 3.0), screen.max + vec2(3.0, 9.0));
        if let Some(back) = back {
            let zones = [back(2), back(1), back(0)]; // the back is seen from behind
            self.glow(body, 4.0, 44.0, |p| {
                let along = (p.x - body.left()) / body.width() * (BACK_LIGHTS - 1) as f32;
                let zone = (along as usize).min(BACK_LIGHTS - 2);
                let part = along - zone as f32;
                zones[zone] * (1.0 - part) + zones[zone + 1] * part
            });
        }
        let middle = body.center_bottom();
        self.fill(
            Rect::from_center_size(middle + vec2(0.0, 9.0), vec2(16.0, 18.0)),
            0.0,
            grey(34),
        );
        self.polygon(
            &[
                (middle.x - 30.0, middle.y + 17.0),
                (middle.x + 30.0, middle.y + 17.0),
                (middle.x + 38.0, middle.y + 22.0),
                (middle.x - 38.0, middle.y + 22.0),
            ],
            grey(42),
        );
        self.fill(body, 4.0, grey(38));
        self.outline(body, 4.0, 0.8, grey(58));
        self.fill(screen, 1.5, Color32::from_rgb(12, 13, 17));

        if back.is_some() {
            let at = body.center_bottom() - vec2(0.0, 5.0);
            let lit = logo == Some(true);
            if lit {
                let light = Rgba::from_rgba_premultiplied(0.55, 0.01, 0.01, 0.0);
                let core = Rect::from_center_size(at, vec2(12.0, 3.0));
                self.glow(core, 1.5, 12.0, |_| light);
            }
            let colour = if lit {
                Color32::from_rgb(255, 96, 88)
            } else {
                grey(70)
            };
            // A slanted eye, roughly like the maker's mark.
            self.polygon(
                &[
                    (at.x - 7.0, at.y - 1.0),
                    (at.x + 7.5, at.y - 2.6),
                    (at.x + 3.5, at.y + 2.4),
                    (at.x - 3.0, at.y + 2.4),
                ],
                colour,
            );
        }
    }

    fn logo_state(&self, top: Pos2, logo: Option<bool>) {
        let Some(on) = logo else { return };
        let text = if on {
            "Front logo: on"
        } else {
            "Front logo: off"
        };
        self.line_of_text(top, 2, MUTED, text);
    }

    /// The PC, seen through its glass side.
    fn case(
        &self,
        board: &dyn Fn(usize) -> Rgba,
        card: Rgba,
        fans: &dyn Fn(usize) -> Rgba,
        board_frame: Option<Color32>,
    ) {
        for x in [CASE.left() + 24.0, CASE.right() - 64.0] {
            self.fill(area(x, CASE.bottom() - 2.0, 40.0, 5.0), 2.0, grey(30));
        }
        self.fill(CASE, 9.0, grey(34));
        self.outline(CASE, 9.0, 1.0, grey(62));
        let inside = CASE.shrink(7.0);
        self.fill(inside, 5.0, Color32::from_rgb(11, 12, 15));
        let inner = Self {
            painter: self.painter.with_clip_rect(self.area(inside)),
            ..*self
        };
        inner.board(board);
        inner.frame(BOARD.expand(4.0), board_frame);
        inner.card(card);
        for middle in [-53.0, 53.0] {
            inner.fan(FANS.center() + vec2(0.0, middle), fans);
        }
        // Reflections on the glass.
        let shine = Color32::from_white_alpha(4);
        let (top, bottom) = (inside.top(), inside.bottom());
        inner.polygon(
            &[(190.0, top), (270.0, top), (150.0, bottom), (70.0, bottom)],
            shine,
        );
        inner.polygon(
            &[(288.0, top), (306.0, top), (186.0, bottom), (168.0, bottom)],
            shine,
        );
    }

    fn board(&self, lights: &dyn Fn(usize) -> Rgba) {
        let (left, top) = (BOARD.left(), BOARD.top());
        // Its lights sit under the lower right edge and shine on the case.
        let bar = area(BOARD.right() - 3.0, 344.0, 4.0, 48.0);
        let along = |p: Pos2| {
            let part = ((p.y - bar.top()) / bar.height()).clamp(0.0, 0.999);
            lights((part * BOARD_LIGHTS as f32) as usize)
        };
        self.glow(bar, 2.0, 64.0, |p| along(p) * 0.8);
        self.fill(BOARD, 3.0, grey(25));
        self.outline(BOARD, 3.0, 0.8, grey(40));
        // Ports and cooling fins, the processor's cooler and the memory.
        self.fill(area(left + 4.0, top + 6.0, 26.0, 70.0), 3.0, grey(42));
        self.fill(area(left + 38.0, top + 5.0, 84.0, 15.0), 3.0, grey(42));
        for fin in 0..9 {
            let x = left + 43.0 + fin as f32 * 9.0;
            self.line(pos2(x, top + 7.0), pos2(x, top + 18.0), 1.0, grey(30));
        }
        let cooler = pos2(left + 82.0, top + 62.0);
        self.disc(cooler, 31.0, grey(33));
        self.disc(cooler, 27.0, grey(20));
        self.disc(cooler, 24.0, grey(29));
        for stick in 0..4 {
            let slot = area(left + 134.0 + stick as f32 * 11.0, top + 24.0, 6.0, 78.0);
            self.fill(slot, 1.5, grey(if stick % 2 == 1 { 56 } else { 34 }));
        }
        // Slots below the card and the cooled chip next to them.
        for y in [160.0, 180.0] {
            self.fill(area(left + 14.0, top + y, 92.0, 5.0), 1.5, grey(38));
        }
        self.fill(area(left + 134.0, top + 160.0, 46.0, 38.0), 4.0, grey(42));
        self.line(
            pos2(left + 142.0, top + 190.0),
            pos2(left + 172.0, top + 168.0),
            1.2,
            grey(58),
        );
        self.fill(bar, 2.0, grey(44));
        self.glow(bar.shrink(1.0), 1.0, 5.0, along);
    }

    fn card(&self, light: Rgba) {
        let strip = area(CARD.left() + 14.0, CARD.bottom() - 7.0, 244.0, 3.0);
        self.glow(CARD.shrink(6.0), 6.0, 60.0, |_| light * 0.55);
        self.fill(CARD, 5.0, grey(36));
        self.outline(CARD, 5.0, 0.8, grey(62));
        self.fill(
            area(CARD.left() - 3.0, CARD.top() - 4.0, 5.0, 46.0),
            1.0,
            grey(84),
        );
        for x in [84.0, 92.0, 100.0] {
            let top = pos2(CARD.left() + x, CARD.top() + 7.0);
            self.line(top, top + vec2(-9.0, 18.0), 2.0, grey(50));
        }
        let name = pos2(CARD.right() - 60.0, CARD.top() + 16.0);
        let logo = |colour: Color32| {
            let font = FontId::proportional(14.0 * self.scale);
            let middle = Align2::CENTER_CENTER;
            self.painter
                .text(self.at(name), middle, "iGame", font, colour);
        };
        logo(grey(78));
        self.fill(strip, 1.5, grey(54));
        if light != DARK {
            let letters = Rect::from_center_size(name, vec2(30.0, 2.0));
            self.glow(letters, 1.0, 17.0, |_| light * 0.12);
            logo(light.into());
            self.glow(strip, 1.5, 7.0, |_| light);
        }
    }

    fn fan(&self, middle: Pos2, lights: &dyn Fn(usize) -> Rgba) {
        const STEPS: usize = 64;
        const HUB: f32 = 14.0;
        const BLADES: usize = 7;
        let colour = |step: usize| {
            // Between two lights, their colours mix.
            let along = (step % STEPS) as f32 / STEPS as f32 * FAN_LIGHTS as f32;
            let part = along.fract();
            lights(along as usize) * (1.0 - part) + lights((along as usize + 1) % FAN_LIGHTS) * part
        };
        let around = |radius: f32, step: usize| {
            middle + Vec2::angled(step as f32 / STEPS as f32 * TAU - TAU / 4.0) * radius
        };

        let total = (0..FAN_LIGHTS).fold(DARK, |sum, i| sum + lights(i));
        let average = total * (0.28 / FAN_LIGHTS as f32);
        let body = Rect::from_center_size(middle, Vec2::splat(FAN * 2.0));
        self.glow(body.shrink(28.0), 14.0, 74.0, |_| average);
        self.fill(body, 6.0, grey(32));
        self.outline(body, 6.0, 0.8, grey(50));
        self.disc(middle, FAN - 2.0, Color32::from_rgb(9, 10, 13));

        // The lights sit in the hub and shine out into the blades.
        let mut mesh = Mesh::default();
        let rings = [(HUB, 1.0), (24.0, 0.6), (35.0, 0.3), (FAN - 3.0, 0.16)];
        for step in 0..=STEPS {
            for (radius, strength) in rings {
                let colour = colour(step) * strength;
                mesh.colored_vertex(self.at(around(radius, step)), colour.into());
            }
        }
        let wide = rings.len() as u32;
        for step in 0..STEPS as u32 {
            for ring in 0..wide - 1 {
                let i = step * wide + ring;
                mesh.add_triangle(i, i + 1, i + wide);
                mesh.add_triangle(i + 1, i + wide, i + wide + 1);
            }
        }
        self.painter.add(mesh);

        for blade in 0..BLADES {
            let start = blade as f32 / BLADES as f32 * TAU;
            let curve: Vec<Pos2> = (0..=6)
                .map(|i| {
                    let part = i as f32 / 6.0;
                    let out = HUB + (FAN - 3.0 - HUB) * part;
                    self.at(middle + Vec2::angled(start + part * 0.75) * out)
                })
                .collect();
            let gap = Stroke::new(3.0 * self.scale, Color32::from_black_alpha(190));
            self.painter.add(Shape::line(curve, gap));
        }
        self.disc(middle, HUB, grey(22));
        self.painter.circle_stroke(
            self.at(middle),
            HUB * self.scale,
            Stroke::new(1.0 * self.scale, grey(46)),
        );
    }

    fn keyboard(&self, lighting: Option<&Lighting>, time: f64) {
        // The real one is off-white. This is how it looks in a dim room.
        const BODY: Color32 = Color32::from_rgb(150, 147, 138);
        const SIDE: Color32 = Color32::from_rgb(132, 129, 121);
        const TOP: Color32 = Color32::from_rgb(178, 174, 164);
        let keys = vec2(KEYS_WIDE, KEYS_HIGH) * KEY;
        let corner = KEYBOARD.center() - keys / 2.0;
        let place = |x: f32, y: f32, width: f32, height: f32| {
            area(
                corner.x + x * KEY,
                corner.y + y * KEY,
                width * KEY,
                height * KEY,
            )
        };
        let lights: Vec<Rgba> = (0..KEYS.len())
            .map(|key| lighting.map_or(DARK, |l| patterns::key(l, key, time)))
            .collect();

        // Around the keyboard shines what the nearest key shows.
        if lights.iter().any(|light| *light != DARK) {
            self.glow(KEYBOARD, 8.0, 14.0, |p| {
                let p = ((p - corner) / KEY).to_pos2();
                let distance = |key: &usize| patterns::middle(*key).distance_sq(p);
                let nearest = (0..KEYS.len()).min_by(|a, b| distance(a).total_cmp(&distance(b)));
                nearest.map_or(DARK, |key| lights[key] * 0.35)
            });
        }
        self.fill(KEYBOARD, 8.0, BODY);
        self.outline(KEYBOARD, 8.0, 1.0, Color32::from_rgb(172, 169, 160));
        // The keys sit in four wells.
        let wells = [
            place(0.0, -0.1, 17.4, 1.2),
            place(0.0, 1.15, 17.4, 5.8),
            place(17.8, -0.1, 3.4, 3.6),
            place(18.9, 4.6, 1.2, 1.3),
            place(17.8, 5.75, 3.4, 1.2),
        ];
        for well in wells {
            self.fill(well, 2.0, Color32::from_rgb(34, 34, 36));
        }
        let gaps = Self {
            painter: self.painter.with_clip_rect(self.area(KEYBOARD)),
            ..*self
        };
        for ((x, y, width), light) in KEYS.iter().zip(&lights) {
            if *light != DARK {
                let cap = place(*x, *y, *width, 1.0);
                gaps.glow(cap.shrink(2.0), 2.0, 6.5, |_| *light);
            }
        }
        for ((x, y, width), light) in KEYS.iter().zip(&lights) {
            let cap = place(*x, *y, *width, 1.0).shrink(0.6);
            let shine = |base: Color32, amount: f32| -> Color32 {
                let base = Rgba::from(base);
                let sum = base + *light * amount;
                Rgba::from_rgb(sum.r(), sum.g(), sum.b()).into()
            };
            self.fill(cap, 2.6, shine(SIDE, 0.3));
            let top = Rect::from_min_max(cap.min + vec2(2.2, 1.0), cap.max - vec2(2.2, 4.0));
            self.fill(top, 2.0, shine(TOP, 0.08));
        }
        // The strip above the arrow keys follows the keyboard's own buttons, not the app.
        let strip = place(18.0, 4.02, 3.0, 0.2);
        self.fill(strip, 2.0, Color32::from_rgb(196, 193, 184));
    }
}
