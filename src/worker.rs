//! Talks to the devices on a background thread, so a slow or unplugged device never freezes the window.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::{JoinHandle, sleep, spawn};
use std::time::{Duration, Instant};

use crate::asus::{self, Monitor};
use crate::display;
use crate::gpu::Card;
use crate::hid::{self, Device};
use crate::light::Light;
use crate::msi::{self, Board};
use crate::v87::{self, Lighting, Presence, V87};

const RESCAN: Duration = Duration::from_secs(2);
/// Waiting for requests can overrun by a Windows clock tick, which would overshoot the colour.
const TICK: Duration = Duration::from_millis(20);
/// No round of the loop takes this long, unless the PC slept. Lights may have lost power then.
const SLEPT: Duration = Duration::from_secs(15);
/// How often to ask a silent monitor about its logo. Every failure holds up the other lights.
const LOGO_TRIES: u8 = 5;

/// What the window asks for. Devices that are `None` stay as they are.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Request {
    pub keyboard: Option<Keys>,
    /// Case fans on the motherboard's light header.
    pub fans: Option<Light>,
    /// Lights on the motherboard itself.
    pub board: Option<Light>,
    /// Graphics card.
    pub card: Option<Light>,
    /// Back of the ASUS monitor.
    pub monitor: Option<Light>,
    /// Logo on the front of the ASUS monitor.
    pub logo: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Keys {
    pub lighting: Lighting,
    /// Send every setting, even those the app believes are already in place.
    pub all: bool,
    pub save: bool,
}

impl Request {
    /// Dragging a slider queues many requests. Only the newest lighting of each device matters, but
    /// a wish to send everything or to save must not get lost.
    fn add(&mut self, newer: Self) {
        self.keyboard = match (self.keyboard, newer.keyboard) {
            (Some(old), Some(new)) => Some(Keys {
                lighting: new.lighting,
                all: old.all || new.all,
                save: old.save || new.save,
            }),
            (old, new) => new.or(old),
        };
        self.fans = newer.fans.or(self.fans);
        self.board = newer.board.or(self.board);
        self.card = newer.card.or(self.card);
        self.monitor = newer.monitor.or(self.monitor);
        self.logo = newer.logo.or(self.logo);
    }
}

/// How the last change to a connected device went.
#[derive(Clone, Default, PartialEq)]
pub struct Link {
    /// True once the device has accepted settings since it was connected.
    pub in_sync: bool,
    pub error: Option<String>,
}

impl Link {
    fn report(&mut self, result: Result<(), String>) {
        self.in_sync = result.is_ok();
        self.error = result
            .err()
            .map(|e| format!("The change did not go through: {e}"));
    }

    fn unopened(error: &str) -> Self {
        Self {
            in_sync: false,
            error: Some(format!("Could not open it: {error}")),
        }
    }
}

#[derive(Clone, Default, PartialEq)]
pub struct Status {
    pub presence: Presence,
    pub keyboard: Link,
    /// The keyboard doesn't answer, or missed something. It gets all its lights once it answers.
    pub asleep: bool,
    /// A solid colour is still on its way to the keyboard.
    pub moving: bool,
    pub saved: bool,
    /// `None` if this PC has no such device.
    pub board: Option<Link>,
    pub card: Option<Link>,
    pub monitor: Option<Link>,
    /// Whether the logo of the ASUS monitor is lit. `None` if it can't be reached.
    pub logo: Option<bool>,
    pub logo_error: Option<String>,
    /// The Samsung monitor is connected. Its light can't be reached from the PC.
    pub samsung: bool,
}

impl Status {
    /// Takes a third of a second or longer, so never do this while a colour is on its way to the keyboard.
    fn switch_logo(&mut self, on: bool) {
        let screens = display::screens();
        let Some(asus) = screens.iter().find(|s| s.is(display::ASUS)) else {
            return;
        };
        match asus.set_logo(on) {
            Ok(()) => (self.logo, self.logo_error) = (Some(on), None),
            Err(e) => self.logo_error = Some(format!("The change did not go through: {e}")),
        }
    }
}

pub struct Worker {
    requests: Option<Sender<Request>>,
    thread: Option<JoinHandle<()>>,
    status: Arc<Mutex<Status>>,
}

impl Worker {
    /// `changed` runs on the worker thread whenever the status changes.
    pub fn start(changed: impl Fn() + Send + 'static) -> Self {
        let (requests, rx) = channel();
        let status = Arc::new(Mutex::new(Status::default()));
        let shared = status.clone();
        let thread = spawn(move || {
            run(&rx, |new| {
                let mut current = shared.lock().unwrap();
                if *current != *new {
                    *current = new.clone();
                    drop(current);
                    changed();
                }
            });
        });
        Self {
            requests: Some(requests),
            thread: Some(thread),
            status,
        }
    }

    pub fn send(&self, request: Request) {
        if let Some(requests) = &self.requests {
            let _ = requests.send(request); // fails only if the worker has died
        }
    }

    pub fn status(&self) -> Status {
        self.status.lock().unwrap().clone()
    }
}

impl Drop for Worker {
    /// Lets a colour that is still on its way arrive. Otherwise it would circle for ever.
    fn drop(&mut self) {
        self.requests = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[derive(Default)]
struct Devices {
    keyboard: Option<V87<Device>>,
    board: Option<Board>,
    card: Option<Card>,
    monitor: Option<Monitor>,
    logo_tries: u8,
}

fn run(requests: &Receiver<Request>, publish: impl Fn(&Status)) {
    let mut status = Status::default();
    let mut devices = Devices::default();
    let mut wanted = Request::default();
    let mut logo = None; // the monitor remembers it, so it is sent only once
    let mut stop_at: Option<Instant> = None;
    let mut next_scan = Instant::now();
    let mut awake = Instant::now();
    loop {
        if awake.elapsed() > SLEPT {
            devices = Devices::default();
            status.logo = None;
            stop_at = None;
        }
        awake = Instant::now();

        // Looking for devices takes a moment, so it waits until a travelling colour has arrived.
        let mut todo = Request::default();
        if stop_at.is_none() && next_scan <= Instant::now() {
            todo = devices.rescan(&mut status, &wanted);
            next_scan = Instant::now() + RESCAN;
        }
        status.moving = stop_at.is_some();
        publish(&status);

        if todo == Request::default() {
            let until = stop_at.map_or(next_scan, |t| t - TICK);
            let wait = until.saturating_duration_since(Instant::now());
            match requests.recv_timeout(wait) {
                Ok(first) => {
                    todo = first;
                    requests.try_iter().for_each(|newer| todo.add(newer));
                }
                Err(e) => {
                    if let (Some(t), Some(k)) = (stop_at.take(), &mut devices.keyboard) {
                        sleep(t.saturating_duration_since(Instant::now()));
                        let result = k.stop();
                        status.asleep = result.is_err();
                        status.keyboard.report(result);
                    }
                    if e == RecvTimeoutError::Disconnected {
                        if let Some(on) = logo {
                            status.switch_logo(on);
                        }
                        return;
                    }
                }
            }
        }
        wanted.add(todo);
        logo = todo.logo.or(logo);

        // The keyboard goes last, because the colour it starts may need to be stopped soon.
        if let (true, Some(board)) = (todo.fans.or(todo.board).is_some(), &devices.board) {
            let result = board.apply(todo.fans.as_ref(), todo.board.as_ref());
            if result.is_err() {
                devices.board = None; // the next scan tries again
            }
            status.board.get_or_insert_default().report(result);
        }
        if let (Some(light), Some(card)) = (todo.card, &devices.card) {
            let result = card.apply(&light);
            if result.is_err() {
                devices.card = None;
            }
            status.card.get_or_insert_default().report(result);
        }
        if let (Some(light), Some(monitor)) = (todo.monitor, &devices.monitor) {
            let result = monitor.apply(&light);
            if result.is_err() {
                devices.monitor = None;
            }
            status.monitor.get_or_insert_default().report(result);
        }
        if let (Some(keys), Some(keyboard), false) =
            (todo.keyboard, &mut devices.keyboard, status.asleep)
        {
            let result = keyboard.apply(&keys.lighting, keys.all);
            stop_at = *result.as_ref().unwrap_or(&None);
            let result = result.and_then(|_| if keys.save { keyboard.save() } else { Ok(()) });
            status.asleep = result.is_err();
            status.keyboard.report(result);
            status.saved = keys.save && !status.asleep;
        }
        if let (None, Some(on)) = (stop_at, logo) {
            status.switch_logo(on);
            logo = None;
        }
    }
}

impl Devices {
    /// Looks for devices that aren't open. Returns what has to be sent to those that now are:
    /// without power they forget their lights.
    fn rescan(&mut self, status: &mut Status, wanted: &Request) -> Request {
        let mut todo = Request::default();
        let paths = hid::paths();
        let presence = v87::locate(&paths);
        if self.keyboard.is_none() || presence != status.presence {
            self.keyboard = None;
            status.keyboard = Link::default();
            status.saved = false;
            status.asleep = true; // until it answers
            if let Presence::Wired(path) | Presence::Wireless(path) = &presence {
                match V87::open(path) {
                    Ok(k) => self.keyboard = Some(k),
                    Err(e) => status.keyboard = Link::unopened(&e),
                }
            }
            status.presence = presence;
        }
        if let Some(keyboard) = &mut self.keyboard {
            match keyboard.answers(!status.asleep) {
                Ok(true) if status.asleep => {
                    status.asleep = false;
                    todo.keyboard = wanted.keyboard.map(|keys| Keys {
                        all: true,
                        save: false,
                        ..keys
                    });
                }
                Ok(true) => {}
                Ok(false) => {
                    status.asleep = true;
                    status.keyboard = Link::default();
                }
                Err(e) => {
                    self.keyboard = None;
                    status.keyboard = Link::unopened(&e);
                }
            }
        }

        match msi::locate(&paths) {
            None => {
                self.board = None;
                status.board = None;
            }
            Some(path) if self.board.is_none() => match Board::open(path) {
                Ok(b) => {
                    self.board = Some(b);
                    status.board.get_or_insert_default();
                    (todo.fans, todo.board) = (wanted.fans, wanted.board);
                }
                Err(e) => status.board = Some(Link::unopened(&e)),
            },
            Some(_) => {}
        }

        match asus::locate(&paths) {
            None => {
                self.monitor = None;
                status.monitor = None;
            }
            Some(path) if self.monitor.is_none() => match Monitor::open(path) {
                Ok(m) => {
                    self.monitor = Some(m);
                    status.monitor.get_or_insert_default();
                    todo.monitor = wanted.monitor;
                }
                Err(e) => status.monitor = Some(Link::unopened(&e)),
            },
            Some(_) => {}
        }

        let screens = display::screens();
        status.samsung = screens.iter().any(|s| s.is(display::SAMSUNG));
        match screens.iter().find(|s| s.is(display::ASUS)) {
            None => {
                self.logo_tries = 0;
                (status.logo, status.logo_error) = (None, None);
            }
            Some(asus) if status.logo.is_none() && self.logo_tries < LOGO_TRIES => {
                self.logo_tries += 1;
                status.logo = asus.logo().ok();
            }
            Some(_) => {}
        }

        if self.card.is_none() {
            match Card::open() {
                Ok(None) => status.card = None,
                Ok(card) => {
                    self.card = card;
                    status.card.get_or_insert_default();
                    todo.card = wanted.card;
                }
                Err(e) => status.card = Some(Link::unopened(&e)),
            }
        }
        todo
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queued_requests_collapse_to_the_newest_and_keep_their_wishes() {
        let keys = |brightness, all, save| Request {
            keyboard: Some(Keys {
                lighting: Lighting {
                    brightness,
                    ..Default::default()
                },
                all,
                save,
            }),
            ..Default::default()
        };
        let fans = |speed| Request {
            fans: Some(Light {
                speed,
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut request = keys(1, true, false);
        request.add(fans(0));
        request.add(keys(2, false, true));
        request.add(fans(2));
        request.add(keys(3, false, false));
        let expected = Request {
            fans: fans(2).fans,
            ..keys(3, true, true)
        };
        assert_eq!(request, expected);
    }
}
