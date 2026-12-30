//! Small command-line front end for the `ak820` crate.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use ak820::screen::{self, Frame};
use ak820::transport::{CONFIG_USAGE_PAGE, SCREEN_USAGE_PAGE, candidates_in, nodes_from};
use ak820::{
    ClockTime, Direction, Effect, Error, Keyboard, Lighting, Recorder, Result, Rgb, Transport,
    layout,
};

const USAGE: &str = "\
usage: ak820ctl [--dry-run] [--no-check] <command>

commands:
  find                         show the keyboard's hidraw nodes (sysfs, read-only)
  clock                        set the keyboard clock to local time
  effects                      list the 20 effects
  effect <id|code> [--color RRGGBB] [--rainbow] [--brightness 0-5] [--speed 0-5]
                   [--direction left|down|up|right]
  color <RRGGBB> [key=RRGGBB ...] [--brightness 0-5]   per-key colours (saved)
  screen <file> [--preview out.png]                     png, jpg, webp, gif (<= 140 frames)
  screen-test [--preview out.png]                       quadrants, border, up arrow
  reset-keys                   factory key tables on both layers, no macros
  layout                       print every key with index and position

--dry-run prints the packets instead of opening the keyboard.
--no-check ignores the keyboard's replies (status and sums).";

struct Args {
    words: Vec<String>,
}

impl Args {
    /// Removes `--name value` and returns the value.
    fn option(&mut self, name: &str) -> Result<Option<String>> {
        let Some(i) = self.words.iter().position(|w| w == name) else {
            return Ok(None);
        };
        if i + 1 >= self.words.len() {
            return Err(Error::invalid(format!("{name} needs a value")));
        }
        self.words.remove(i);
        Ok(Some(self.words.remove(i)))
    }

    /// Removes `--name` and says whether it was there.
    fn flag(&mut self, name: &str) -> bool {
        let found = self.words.iter().position(|w| w == name);
        found.map(|i| self.words.remove(i)).is_some()
    }

    fn number(&mut self, name: &str, default: u8) -> Result<u8> {
        match self.option(name)? {
            Some(v) => v
                .parse()
                .map_err(|_| Error::invalid(format!("{name}: '{v}' is not a number"))),
            None => Ok(default),
        }
    }
}

fn print_effects() {
    for e in Effect::ALL {
        println!("{:2}  {:<11} {}", e.code(), e.id(), e.name_ru());
    }
}

fn print_layout() {
    for k in layout::keys() {
        let fixed = if k.fn_layer_allowed() {
            ""
        } else {
            "  (fixed on Fn layer)"
        };
        println!(
            "{:3}  {:<10} {:<10} code {:02X}  x {:5.2} y {:4.2} w {:4.2}{fixed}",
            k.index,
            k.id,
            k.label,
            k.code,
            k.x(),
            k.y(),
            k.width(),
        );
    }
}

fn find() -> Result<()> {
    let candidates = candidates_in(Path::new("/sys/class/hidraw"))?;
    for c in &candidates {
        let role = match c.usage_page {
            Some(CONFIG_USAGE_PAGE) => "config",
            Some(SCREEN_USAGE_PAGE) => "screen",
            _ => "",
        };
        let page = c.usage_page.map_or("?".into(), |p| format!("{p:04X}"));
        let node = c.node.display();
        println!(
            "{node}  pid {:04x}  usage page {page}  {role}",
            c.product_id
        );
    }
    let nodes = nodes_from(&candidates)?;
    let (config, screen) = (nodes.config.display(), nodes.screen.display());
    println!("using config {config} and screen {screen}");
    Ok(())
}

fn lighting(args: &mut Args) -> Result<Lighting> {
    let direction = match args.option("--direction")? {
        Some(d) => {
            Direction::parse(&d).ok_or_else(|| Error::invalid(format!("bad direction '{d}'")))?
        }
        None => Direction::Left,
    };
    let color = match args.option("--color")? {
        Some(c) => Rgb::parse_hex(&c)?,
        None => Rgb::new(255, 255, 255),
    };
    let rainbow = args.flag("--rainbow");
    let brightness = args.number("--brightness", 5)?;
    let speed = args.number("--speed", 3)?;
    let name = args
        .words
        .first()
        .ok_or_else(|| Error::invalid("effect needs a name"))?;
    let effect =
        Effect::parse(name).ok_or_else(|| Error::invalid(format!("unknown effect '{name}'")))?;
    Ok(Lighting {
        effect,
        color,
        rainbow,
        brightness,
        speed,
        direction,
    })
}

fn key_colors(args: &mut Args) -> Result<(Vec<(u8, Rgb)>, u8)> {
    let brightness = args.number("--brightness", 5)?;
    let (base, overrides) = args
        .words
        .split_first()
        .ok_or_else(|| Error::invalid("color needs RRGGBB"))?;
    let base = Rgb::parse_hex(base)?;
    let mut colors: Vec<(u8, Rgb)> = layout::keys().iter().map(|k| (k.index, base)).collect();
    for spec in overrides {
        let (name, hex) = spec
            .split_once('=')
            .ok_or_else(|| Error::invalid(format!("'{spec}': use key=RRGGBB")))?;
        let key =
            layout::find(name).ok_or_else(|| Error::invalid(format!("unknown key '{name}'")))?;
        let color = Rgb::parse_hex(hex)?;
        for entry in colors.iter_mut().filter(|(i, _)| *i == key.index) {
            entry.1 = color;
        }
    }
    Ok((colors, brightness))
}

fn screen_frames(args: &Args, test: bool) -> Result<Vec<Frame>> {
    if test {
        return Ok(vec![Frame::from_rgb(&screen::test_pattern(), 0)?]);
    }
    let path = args
        .words
        .first()
        .ok_or_else(|| Error::invalid("screen needs a file"))?;
    let loaded = screen::load(Path::new(path))?;
    if loaded.dropped > 0 {
        let max = screen::MAX_FRAMES;
        eprintln!(
            "warning: {} frames over the limit of {max} left out",
            loaded.dropped
        );
    }
    Ok(loaded.frames)
}

fn upload<T: Transport>(
    kb: &mut Keyboard<T>,
    frames: &[Frame],
    preview: Option<PathBuf>,
) -> Result<()> {
    let payload = screen::encode(frames)?;
    if let Some(path) = preview {
        let image =
            screen::decode_frame(&payload, 0).ok_or_else(|| Error::invalid("empty payload"))?;
        image.save(&path)?;
        println!(
            "preview of frame 1 (decoded from the payload) written to {}",
            path.display()
        );
    }
    let blocks = payload.len() / 4096;
    println!(
        "{} frame(s), {} bytes, {blocks} blocks",
        frames.len(),
        payload.len()
    );
    let report = kb.upload_screen(frames, |done, total| {
        if done == total || done % 50 == 0 {
            eprintln!("  block {done}/{total}");
        }
    })?;
    for (block, head) in &report.odd_acks {
        eprintln!("warning: block {block} acknowledged with {head:02X?}, expected 01 5A 02");
    }
    println!(
        "uploaded; payload sum {:04X}, commit reply sum {:04X}, stale reports drained {}",
        report.payload_sum, report.commit_sum, report.drained
    );
    Ok(())
}

fn run<T: Transport>(kb: &mut Keyboard<T>, command: &str, args: &mut Args) -> Result<()> {
    match command {
        "clock" => kb.sync_clock(&ClockTime::now_local()),
        "effect" => kb.set_lighting(&lighting(args)?),
        "color" => {
            let (colors, brightness) = key_colors(args)?;
            kb.set_key_colors(&colors, brightness)
        }
        "screen" | "screen-test" => {
            let preview = args.option("--preview")?.map(PathBuf::from);
            let frames = screen_frames(args, command == "screen-test")?;
            upload(kb, &frames, preview)
        }
        "reset-keys" => kb.reset_keys(),
        _ => Err(Error::invalid(format!(
            "unknown command '{command}'\n\n{USAGE}"
        ))),
    }
}

fn main() -> ExitCode {
    let mut args = Args {
        words: std::env::args().skip(1).collect(),
    };
    let dry_run = args.flag("--dry-run");
    let no_check = args.flag("--no-check");
    if args.words.is_empty() || args.flag("--help") || args.flag("-h") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let command = args.words.remove(0);
    let result = match command.as_str() {
        "effects" => {
            print_effects();
            Ok(())
        }
        "layout" => {
            print_layout();
            Ok(())
        }
        "find" => find(),
        _ if dry_run => {
            let mut kb = Keyboard::new(Recorder::new());
            let result = run(&mut kb, &command, &mut args);
            for event in &kb.transport().events {
                println!("{event}");
            }
            result
        }
        _ => Keyboard::open().and_then(|kb| {
            let mut kb = kb.with_reply_checks(!no_check);
            run(&mut kb, &command, &mut args)
        }),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("ak820ctl: {e}");
            ExitCode::FAILURE
        }
    }
}
