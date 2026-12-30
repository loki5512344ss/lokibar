//! The only thread that talks to the keyboard. Jobs run one after another.
//!
//! `LOKIBAR_AK820_DRY=1` sends everything to a recorder instead of the device.

use std::sync::mpsc;
use std::time::Duration;

use ak820::screen::Frame;
use ak820::{
    ClockTime, Error, Keyboard, Keymap, Lighting, Recorder, Rgb, SystemSettings, Transport,
};

/// Which part of the saved state a job writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Light,
    /// The effect colour, rewritten because the wallpaper changed.
    Follow,
    Keys,
    System,
    Clock,
    Screen,
    /// The night schedule: `true` puts the light out, `false` brings it back.
    Night(bool),
    /// Pulses for a notification; nothing is saved.
    Flash,
}

pub enum Job {
    Lighting(Lighting, Part),
    Paint(Vec<(u8, Rgb)>, u8, Part),
    /// A wave of one colour over what the keys show now (black if not listed).
    Flash(Rgb, Vec<(u8, Rgb)>),
    Keys(Keymap),
    System(SystemSettings),
    Clock,
    Screen(Vec<Frame>),
}

impl Job {
    pub fn part(&self) -> Part {
        match self {
            Self::Lighting(_, part) => *part,
            Self::Paint(_, _, part) => *part,
            Self::Flash(..) => Part::Flash,
            Self::Keys(_) => Part::Keys,
            Self::System(_) => Part::System,
            Self::Clock => Part::Clock,
            Self::Screen(_) => Part::Screen,
        }
    }
}

/// Why a job failed, in the terms the panel shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// The keyboard is not plugged in by cable.
    Missing,
    /// No permission to open its hidraw node.
    Denied,
    Busy,
    /// Anything else; the details go to the log.
    Failed,
}

impl Fault {
    pub fn of(error: &Error) -> Self {
        match error {
            Error::NotFound { .. } => Self::Missing,
            Error::PermissionDenied { .. } => Self::Denied,
            Error::Busy => Self::Busy,
            _ => Self::Failed,
        }
    }
}

/// What the worker reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Progress(usize, usize),
    Done(Part),
    Failed(Part, Fault),
}

pub struct Worker {
    jobs: mpsc::Sender<Job>,
}

impl Worker {
    /// Starts the thread; `report` gets every event.
    pub fn spawn(report: impl Fn(Event) + Send + 'static) -> Self {
        let dry = std::env::var_os("LOKIBAR_AK820_DRY").is_some_and(|v| v != "0");
        Self::with_mode(dry, report)
    }

    /// Like [`Worker::spawn`]; `dry` sends to a recorder instead of the device.
    pub fn with_mode(dry: bool, report: impl Fn(Event) + Send + 'static) -> Self {
        let (jobs, queue) = mpsc::channel::<Job>();
        std::thread::spawn(move || {
            for job in queue {
                let part = job.part();
                let result = if dry {
                    dry_run(job, &report)
                } else {
                    Keyboard::open().and_then(|mut kb| run(&mut kb, job, &report))
                };
                report(match result {
                    Ok(()) => Event::Done(part),
                    Err(e) => {
                        eprintln!("lokibar: keyboard: {e}");
                        Event::Failed(part, Fault::of(&e))
                    }
                });
            }
        });
        Self { jobs }
    }

    pub fn send(&self, job: Job) -> bool {
        self.jobs.send(job).is_ok()
    }
}

fn run<T: Transport>(kb: &mut Keyboard<T>, job: Job, report: &impl Fn(Event)) -> ak820::Result<()> {
    match job {
        Job::Lighting(lighting, _) => kb.set_lighting(&lighting),
        Job::Paint(colors, brightness, _) => kb.set_key_colors(&colors, brightness),
        Job::Flash(color, base) => flash(kb, color, &base),
        Job::Keys(keymap) => kb.set_keymap(&keymap),
        Job::System(settings) => kb.set_system(&settings),
        Job::Clock => kb.sync_clock(&ClockTime::now_local()),
        Job::Screen(frames) => kb
            .upload_screen(&frames, |done, total| {
                report(Event::Progress(done, total));
            })
            .map(|_| ()),
    }
}

/// Builds every packet against a recorder and takes a little time, like the device.
fn dry_run(job: Job, report: &impl Fn(Event)) -> ak820::Result<()> {
    let screen = matches!(job, Job::Screen(_));
    let mut kb = Keyboard::new(Recorder::new());
    run(&mut kb, job, &|event| {
        if let Event::Progress(..) = event {
            std::thread::sleep(Duration::from_millis(40));
        }
        report(event);
    })?;
    let packets = kb.transport().features().len();
    let blocks = kb.transport().screen_blocks().len();
    eprintln!("lokibar: keyboard dry run: {packets} packets, {blocks} screen blocks");
    if !screen {
        std::thread::sleep(Duration::from_millis(600));
    }
    Ok(())
}

/// How long the notification wave lasts.
const FLASH: Duration = Duration::from_millis(1400);
/// About 20 frames a second, below the keyboard's 23.
const FLASH_FRAME: Duration = Duration::from_millis(50);
/// Key units the ring travels in a second, and its half width.
const SPEED: f32 = 14.0;
const RING: f32 = 1.5;
/// Start time and strength of the two rings.
const RINGS: [(f32, f32); 2] = [(0.0, 1.0), (0.4, 0.6)];

/// One frame `t` seconds after a notification: rings spreading from the middle.
pub fn wave_frame(t: f32, color: Rgb, base: &[(u8, Rgb)]) -> Vec<(u8, Rgb)> {
    let keys = ak820::layout::keys();
    let middle = |k: &ak820::layout::KeyInfo| (k.x() + k.width() / 2.0, k.y() + k.height() / 2.0);
    let width = keys.iter().map(|k| k.x() + k.width()).fold(0.0, f32::max);
    let height = keys.iter().map(|k| k.y() + k.height()).fold(0.0, f32::max);
    keys.iter()
        .map(|key| {
            let (x, y) = middle(key);
            let distance = (x - width / 2.0).hypot(y - height / 2.0);
            let level = RINGS
                .iter()
                .filter(|(delay, _)| t >= *delay)
                .map(|(delay, strength)| {
                    let off = (distance - (t - delay) * SPEED) / RING;
                    strength * (-off * off).exp()
                })
                .fold(0.0, f32::max);
            let under = base
                .iter()
                .find(|(index, _)| *index == key.index)
                .map_or(Rgb::new(0, 0, 0), |(_, c)| *c);
            let mix = |from: u8, to: u8| {
                (f32::from(from) + (f32::from(to) - f32::from(from)) * level).round() as u8
            };
            let rgb = Rgb::new(
                mix(under.r, color.r),
                mix(under.g, color.g),
                mix(under.b, color.b),
            );
            (key.index, rgb)
        })
        .collect()
}

/// Live frames only: the keyboard returns to its saved effect when they stop.
/// The last frame is the plain base, so nothing of the wave stays lit.
fn flash<T: Transport>(kb: &mut Keyboard<T>, color: Rgb, base: &[(u8, Rgb)]) -> ak820::Result<()> {
    let start = std::time::Instant::now();
    while start.elapsed() < FLASH {
        let tick = std::time::Instant::now();
        kb.live_colors(&wave_frame(start.elapsed().as_secs_f32(), color, base))?;
        std::thread::sleep(FLASH_FRAME.saturating_sub(tick.elapsed()));
    }
    kb.live_colors(&wave_frame(FLASH.as_secs_f32() * 2.0, color, base))
}
