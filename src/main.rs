//! madctl — offline configuration tool for the MADLIONS MAD60 HE V2.
//!
//! Every write is gated by the firmware capability table in
//! `features::firmware`; unknown firmware is read-only unless
//! `--unverified-firmware` is given.

mod overlay;

use madctl::{device, features, iap, libhmk, proto, switches};

use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand};
use device::Keyboard;
use features::{advanced as adv, firmware, keymap as km, lighting as lt, performance as perf};
use proto::{COLS, KEYS, ROWS};
use std::io::{BufRead, Write};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

#[derive(Parser)]
#[command(version, about = "Offline configurator for the MADLIONS MAD60 HE V2. Keys can be given by legend (A, Esc, Space) or as ROW,COL; `madctl keys` lists them.")]
struct Cli {
    /// Allow writes on a firmware version madctl has not been checked against
    #[arg(long, global = true)]
    unverified_firmware: bool,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Summary of everything on the keyboard
    Info,
    /// What this firmware supports (writes to anything else are refused)
    Firmware,
    /// Key legends and their ROW,COL positions
    Keys,
    /// Actuation point: how deep a key must go before it counts as pressed
    Actuation { #[command(subcommand)] action: Option<ActuationCmd> },
    /// Rapid trigger: re-trigger/release on direction change instead of a fixed point
    Rt { #[command(subcommand)] action: Option<RtCmd> },
    /// Deadzone: ignored travel at the very top and very bottom of every key
    Deadzone { #[command(subcommand)] action: Option<DeadzoneCmd> },
    /// Switch type per key (decides the usable travel range)
    Switch { #[command(subcommand)] action: Option<SwitchCmd> },
    /// Competitive mode and false-touch prevention
    Mode { #[command(subcommand)] action: Option<ModeCmd> },
    /// Bottom-out calibration (press every key fully, then Enter)
    Calibrate,
    /// Live key depth; press keys to see their position and how deep they go
    Watch {
        #[command(flatten)] keys: KeyArgs,
        /// Stop by itself after this many seconds (no Enter needed) and print a sensor report
        #[arg(long)] seconds: Option<u64>,
    },
    /// Backlight effect, brightness, speed, colour, per-key colours
    Light { #[command(subcommand)] action: Option<LightCmd> },
    /// Key bindings on the four layers
    Keymap { #[command(subcommand)] action: Option<KeymapCmd> },
    /// Macros M1-M16
    Macro { #[command(subcommand)] action: Option<MacroCmd> },
    /// Advanced keys: DKS, hold/tap, toggle, Rappy Snappy, SOCD
    Advanced { #[command(subcommand)] action: Option<AdvancedCmd> },
    /// WASD/arrow swap, Mac mode, Windows-key lock, NKRO
    Features { #[command(subcommand)] action: Option<FeaturesCmd> },
    /// Save every setting to a JSON file
    Backup { file: String },
    /// Write every setting from a JSON backup back to the keyboard
    Restore { file: String },
    /// Live board health: chip temperature, 3.3V rail, CPU clock, and scan speed (Custom v2.11+)
    Health {
        /// Continuously refresh every 1 second until Ctrl+C
        #[arg(long)]
        watch: bool,
    },
    /// OBS telemetry HUD and browser Config GUI (Windows only; runs a 4 Hz read-only HID probe by default unless --no-probe is set)
    Overlay {
        /// Local HTTP server port
        #[arg(long, default_value_t = 9001)]
        port: u16,
        /// Firmware / profile label displayed in the HUD header (default: auto-synced from keyboard or "LeiifaMLv2")
        #[arg(long)]
        label: Option<String>,
        /// Comma-separated watched keys (e.g. B,C or Z,X or W,A,S,D,Space)
        #[arg(long, default_value = "B,C")]
        keys: String,
        /// HUD layout: compact or full
        #[arg(long, default_value = "compact", value_parser = parse_overlay_layout)]
        layout: String,
        /// HUD theme: leiifa or stock (default: auto-synced from keyboard or "leiifa")
        #[arg(long, value_parser = parse_overlay_theme)]
        theme: Option<String>,
        /// Do not automatically open the Config GUI in the default browser
        #[arg(long)]
        no_open: bool,
        /// Disable the 4 Hz full-board Hall sensor readout probe (pure passive keystroke mode)
        #[arg(long)]
        no_probe: bool,
    },
    /// Send a raw 32-byte request (hex bytes). Read-only unless --write
    Raw { bytes: Vec<String>, #[arg(long)] write: bool },
}

#[derive(Args, Clone, Default)]
struct KeyArgs {
    /// Key legend (A, Esc, Space) or ROW,COL; repeatable
    #[arg(long = "key", value_parser = parse_key)] keys: Vec<(u8, u8)>,
    /// Every physical key (the 9 empty matrix slots are left alone)
    #[arg(long, conflicts_with = "keys")] all: bool,
}

#[derive(Subcommand)]
enum ActuationCmd {
    Show,
    Set {
        mm: f32,
        #[command(flatten)] keys: KeyArgs,
        /// Skip the switch-type travel limit check
        #[arg(long)] force: bool,
    },
}

#[derive(Subcommand)]
enum RtCmd {
    Show,
    Set {
        /// How far the key must go down again (after lifting) to re-trigger, mm
        #[arg(long)] press: Option<f32>,
        /// How far the key must lift to release, mm
        #[arg(long)] release: Option<f32>,
        #[arg(long, conflicts_with = "off")] on: bool,
        #[arg(long)] off: bool,
        #[command(flatten)] keys: KeyArgs,
        #[arg(long)] force: bool,
    },
}

#[derive(Subcommand)]
enum DeadzoneCmd {
    Show,
    Set { #[arg(long)] top: Option<f32>, #[arg(long)] bottom: Option<f32>, #[arg(long)] force: bool },
}

#[derive(Subcommand)]
enum SwitchCmd {
    Show,
    /// Known switch types and their travel ranges
    List,
    Set { id: u8, #[command(flatten)] keys: KeyArgs },
}

#[derive(Subcommand)]
enum ModeCmd {
    Show,
    Set {
        /// on|off — finer steps (0.01 mm) and 0.01 mm minimum rapid trigger
        #[arg(long, value_parser = parse_onoff)] competitive: Option<bool>,
        /// on|off — filters accidental brushes of keys
        #[arg(long, value_parser = parse_onoff)] false_touch: Option<bool>,
    },
}

#[derive(Subcommand)]
enum LightCmd {
    Show,
    /// List the backlight effects
    Effects,
    Set {
        /// Effect name or number (see `madctl light effects`)
        #[arg(long)] effect: Option<lt::Effect>,
        /// Brightness 1-100 %
        #[arg(long)] brightness: Option<u8>,
        /// Speed 1-100 %
        #[arg(long)] speed: Option<u8>,
        /// Main colour, #RRGGBB or R,G,B
        #[arg(long)] color: Option<lt::Rgb>,
    },
    /// Show the per-key colours used by the Custom effect
    Colors,
    /// Paint keys for the Custom effect (saved to the keyboard)
    Paint { color: lt::Rgb, #[command(flatten)] keys: KeyArgs },
}

#[derive(Subcommand)]
enum KeymapCmd {
    Show {
        /// 0 Windows base, 1 Windows Fn, 2 Mac base, 3 Mac Fn
        #[arg(long, default_value_t = 0)] layer: u8,
    },
    Set {
        layer: u8,
        #[arg(value_parser = parse_key)] key: (u8, u8),
        /// Key name (see `madctl keymap codes`) or hex like 0x0029
        code: String,
    },
    /// Put a key back to its factory binding
    Reset { layer: u8, #[arg(value_parser = parse_key)] key: (u8, u8) },
    /// List every key you can bind
    Codes {
        /// Only show names/descriptions containing this text
        filter: Option<String>,
    },
}

#[derive(Subcommand)]
enum MacroCmd {
    Show,
    /// Record a macro: steps like +LCTRL +C -C -LCTRL; add @ms for the wait after a step (default 10)
    Set {
        /// Slot 1-16
        slot: usize,
        #[arg(required = true, allow_hyphen_values = true)] steps: Vec<String>,
    },
    Clear { slot: usize },
}

#[derive(Subcommand)]
enum AdvancedCmd {
    Show,
    /// Hold/tap: one key on a quick tap, another while held
    Mt {
        layer: u8,
        #[arg(value_parser = parse_key)] key: (u8, u8),
        #[arg(long)] tap: String,
        #[arg(long)] hold: String,
        /// How long to hold before it counts as held, 10-1000 ms
        #[arg(long, default_value_t = 200)] ms: u16,
    },
    /// Toggle: a tap latches the key down, the next tap lets go
    Tgl {
        layer: u8,
        #[arg(value_parser = parse_key)] key: (u8, u8),
        /// Key to latch
        #[arg(long = "send")] send: String,
    },
    /// Dynamic keystroke: up to 4 keys, each with its own action at 4 points
    Dks {
        layer: u8,
        #[arg(value_parser = parse_key)] key: (u8, u8),
        /// KEY:P1,P2,P3,P4 with each point none|tap|hold2|hold3|hold4.
        /// Points: 1 pressed past the first point, 2 bottomed out,
        /// 3 starting to rise from the bottom, 4 fully released. Repeat up to 4 times.
        #[arg(long = "bind", required = true)] binds: Vec<String>,
    },
    /// Rappy Snappy / SOCD between two keys
    Pair {
        /// rs | socd-last | socd-first-key | socd-second-key | socd-neutral
        #[arg(long)] mode: String,
        #[arg(value_parser = parse_key)] key1: (u8, u8),
        #[arg(value_parser = parse_key)] key2: (u8, u8),
        /// Trigger travel for the pair, mm
        #[arg(long, default_value_t = 1.5)] travel: f32,
        /// Rapid trigger on for both keys
        #[arg(long)] rt: bool,
    },
    /// Delete a Rappy Snappy / SOCD pair
    PairClear { slot: u8 },
    /// Remove an advanced key from a key and give it a normal binding back
    Unbind {
        layer: u8,
        #[arg(value_parser = parse_key)] key: (u8, u8),
        /// Binding to put back (default: the factory key)
        #[arg(long)] code: Option<String>,
    },
}

#[derive(Subcommand)]
enum FeaturesCmd {
    Show,
    Set {
        /// on|off — WASD act as arrow keys and arrows as WASD
        #[arg(long, value_parser = parse_onoff)] wasd_swap: Option<bool>,
        /// on|off — use the Mac layers
        #[arg(long, value_parser = parse_onoff)] mac: Option<bool>,
        /// on|off — Windows key does nothing
        #[arg(long, value_parser = parse_onoff)] win_lock: Option<bool>,
        /// on = all keys at once (NKRO), off = 6-key rollover
        #[arg(long, value_parser = parse_onoff)] nkro: Option<bool>,
    },
}

// ---------------------------------------------------------------- parsing

fn parse_key(s: &str) -> Result<(u8, u8), String> {
    if let Some((r, c)) = s.split_once(',') {
        let r: u8 = r.trim().parse().map_err(|_| "bad row")?;
        let c: u8 = c.trim().parse().map_err(|_| "bad col")?;
        if r as usize >= ROWS || c as usize >= COLS {
            return Err(format!("key out of range (rows 0-{}, cols 0-{})", ROWS - 1, COLS - 1));
        }
        if !is_physical(r as usize, c as usize) {
            return Err(format!("row {r}, col {c} is an empty matrix slot (no physical key)"));
        }
        return Ok((r, c));
    }
    km::LAYOUT
        .iter()
        .find(|k| k.label.eq_ignore_ascii_case(s.trim()))
        .map(|k| (k.row, k.col))
        .ok_or_else(|| format!("no key labelled {s:?}; run `madctl keys` or use ROW,COL"))
}

fn parse_onoff(s: &str) -> Result<bool, String> {
    match s.to_ascii_lowercase().as_str() {
        "on" | "1" | "true" | "yes" => Ok(true),
        "off" | "0" | "false" | "no" => Ok(false),
        _ => Err("expected on or off".into()),
    }
}

fn parse_overlay_layout(s: &str) -> Result<String, String> {
    match s.trim().to_ascii_lowercase().as_str() {
        "compact" => Ok("compact".into()),
        "full" => Ok("full".into()),
        _ => Err("expected compact or full".into()),
    }
}

fn parse_overlay_theme(s: &str) -> Result<String, String> {
    match s.trim().to_ascii_lowercase().as_str() {
        "leiifa" => Ok("leiifa".into()),
        "stock" => Ok("stock".into()),
        _ => Err("expected leiifa or stock".into()),
    }
}

fn parse_hex(s: &str) -> Result<u16> {
    let t = s.trim_start_matches("0x").trim_start_matches("0X");
    u16::from_str_radix(t, 16).with_context(|| format!("bad hex value {s}"))
}

fn onoff(b: bool) -> &'static str {
    if b { "on" } else { "off" }
}

fn is_physical(r: usize, c: usize) -> bool {
    km::physical_key(r as u8, c as u8).is_some()
}

fn key_name(r: u8, c: u8) -> String {
    km::physical_key(r, c).map_or(format!("{r},{c}"), |k| k.label.to_string())
}

impl KeyArgs {
    fn require(&self) -> Result<()> {
        if !self.all && self.keys.is_empty() {
            bail!("choose keys with --key (repeatable) or --all");
        }
        Ok(())
    }
    fn targets(&self) -> Vec<(u8, u8)> {
        if self.all { km::LAYOUT.iter().map(|k| (k.row, k.col)).collect() } else { self.keys.clone() }
    }
}

fn print_grid<T>(title: &str, values: &[T], fmt: impl Fn(&T) -> String) {
    println!("{title}");
    print!("     ");
    for c in 0..COLS {
        print!("{c:>7}");
    }
    println!();
    for r in 0..ROWS {
        print!("row{r} ");
        for c in 0..COLS {
            let cell = if is_physical(r, c) { fmt(&values[proto::key_index(r, c)]) } else { "·".into() };
            print!("{cell:>7}");
        }
        println!();
    }
}

fn switch_limits(t: u8) -> (f32, f32) {
    switches::get(t).map_or((3.5, 3.51), |s| (s.travel_max, s.rt_max))
}

fn enter_flag() -> Arc<AtomicBool> {
    let flag = Arc::new(AtomicBool::new(false));
    let f = flag.clone();
    std::thread::spawn(move || {
        let _ = std::io::stdin().lock().read_line(&mut String::new());
        f.store(true, Ordering::SeqCst);
    });
    flag
}

// ---------------------------------------------------------------- main

struct Ctx {
    kb: Keyboard,
    he: String,
    caps: firmware::Capabilities,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    // commands that need no keyboard
    match &cli.cmd {
        Cmd::Switch { action: Some(SwitchCmd::List) } => {
            list_switches();
            return Ok(());
        }
        Cmd::Keys => {
            list_keys();
            return Ok(());
        }
        Cmd::Light { action: Some(LightCmd::Effects) } => {
            list_effects();
            return Ok(());
        }
        Cmd::Keymap { action: Some(KeymapCmd::Codes { filter }) } => {
            list_codes(filter.as_deref());
            return Ok(());
        }
        Cmd::Health { watch } => return health(*watch),
        Cmd::Overlay { port, label, keys, layout, theme, no_open, no_probe } => {
            let defaults = overlay::OverlayConfig::default();
            return overlay::run(
                *port,
                overlay::OverlayConfig {
                    label: label.clone().unwrap_or(defaults.label),
                    keys: keys.clone(),
                    layout: layout.clone(),
                    theme: theme.clone().unwrap_or(defaults.theme),
                    probe: !*no_probe,
                    ..defaults
                },
                *no_open,
                label.is_some(),
                theme.is_some(),
            );
        }
        _ => {}
    }
    let mut kb = Keyboard::open()?;
    let he = proto::he_version(&mut kb)?;
    let mut caps = firmware::capabilities(&he);
    if cli.unverified_firmware && caps.verified_on == "unknown" {
        eprintln!("warning: firmware {he} has not been checked with madctl; writing anyway");
        caps = firmware::FIRMWARE_1_01;
    }
    let mut c = Ctx { kb, he, caps };
    run(&mut c, cli.cmd)
}

fn run(c: &mut Ctx, cmd: Cmd) -> Result<()> {
    let kb = &mut c.kb;
    let caps = c.caps;
    match cmd {
        Cmd::Info => info(c),
        Cmd::Firmware => {
            println!("HE firmware {} — table verified on: {}", c.he, caps.verified_on);
            for (name, ok) in caps.rows() {
                println!("  {} {name}", if ok { "yes" } else { " no" });
            }
            println!("Write paths confirmed on this keyboard:");
            for (area, what, date) in firmware::WRITE_VERIFIED_1_01 {
                println!("  {area}: {what} ({date})");
            }
            Ok(())
        }
        Cmd::Keys
        | Cmd::Switch { action: Some(SwitchCmd::List) }
        | Cmd::Health { .. }
        | Cmd::Overlay { .. } => unreachable!(),
        Cmd::Actuation { action } => match action.unwrap_or(ActuationCmd::Show) {
            ActuationCmd::Show => {
                print_grid("Actuation point (mm):", &proto::get_actuation_all(kb)?, |x| format!("{x:.2}"));
                Ok(())
            }
            ActuationCmd::Set { mm, keys, force } => {
                caps.require(caps.travel, "Actuation")?;
                set_actuation(kb, mm, &keys, force)
            }
        },
        Cmd::Rt { action } => match action.unwrap_or(RtCmd::Show) {
            RtCmd::Show => {
                let v = proto::get_rt_all(kb)?;
                print_grid("Rapid trigger:", &v, |r| onoff(r.on).into());
                print_grid("Re-press distance (mm):", &v, |r| format!("{:.2}", r.press));
                print_grid("Release distance (mm):", &v, |r| format!("{:.2}", r.release));
                Ok(())
            }
            RtCmd::Set { press, release, on, off, keys, force } => {
                caps.require(caps.travel, "Rapid trigger")?;
                let enable = if on { Some(true) } else if off { Some(false) } else { None };
                set_rt(kb, press, release, enable, &keys, force)
            }
        },
        Cmd::Deadzone { action } => match action.unwrap_or(DeadzoneCmd::Show) {
            DeadzoneCmd::Show => {
                let d = proto::get_deadzone(kb)?;
                println!("Deadzone: top {:.2} mm, bottom {:.2} mm", d.top, d.bottom);
                Ok(())
            }
            DeadzoneCmd::Set { top, bottom, force } => {
                caps.require(caps.travel, "Deadzone")?;
                let mut d = proto::get_deadzone(kb)?;
                d.top = top.unwrap_or(d.top);
                d.bottom = bottom.unwrap_or(d.bottom);
                if !force {
                    perf::check_deadzone(&d)?;
                }
                proto::set_deadzone(kb, &d)?;
                let b = proto::get_deadzone(kb)?;
                println!("Deadzone now: top {:.2} mm, bottom {:.2} mm", b.top, b.bottom);
                Ok(())
            }
        },
        Cmd::Switch { action } => match action.unwrap_or(SwitchCmd::Show) {
            SwitchCmd::Show => {
                let t = proto::get_switch_types(kb)?;
                print_grid("Switch type per key:", &t, |x| x.to_string());
                summarize_types(&t);
                Ok(())
            }
            SwitchCmd::List => unreachable!(),
            SwitchCmd::Set { id, keys } => {
                caps.require(caps.switch_type, "Switch type")?;
                set_switch(kb, id, &keys)
            }
        },
        Cmd::Mode { action } => match action.unwrap_or(ModeCmd::Show) {
            ModeCmd::Show => {
                println!("Competitive mode:        {}", onoff(perf::get_competitive_mode(kb)?.on));
                println!("False-touch prevention:  {}", onoff(perf::get_false_touch_prevention(kb)?.on));
                Ok(())
            }
            ModeCmd::Set { competitive, false_touch } => {
                caps.require(caps.mode_switches, "Competitive / false-touch")?;
                if let Some(on) = competitive {
                    perf::set_competitive_mode(kb, perf::CompetitiveMode { on })?;
                }
                if let Some(on) = false_touch {
                    perf::set_false_touch_prevention(kb, perf::FalseTouchPrevention { on })?;
                }
                run(c, Cmd::Mode { action: Some(ModeCmd::Show) })
            }
        },
        Cmd::Calibrate => {
            caps.require(caps.calibration, "Calibration")?;
            calibrate(kb)
        }
        Cmd::Watch { keys, seconds } => watch(kb, &keys, seconds),
        Cmd::Light { action } => light(c, action.unwrap_or(LightCmd::Show)),
        Cmd::Keymap { action } => keymap(c, action.unwrap_or(KeymapCmd::Show { layer: 0 })),
        Cmd::Macro { action } => macros(c, action.unwrap_or(MacroCmd::Show)),
        Cmd::Advanced { action } => advanced(c, action.unwrap_or(AdvancedCmd::Show)),
        Cmd::Features { action } => match action.unwrap_or(FeaturesCmd::Show) {
            FeaturesCmd::Show => {
                let f = adv::get_features(kb)?;
                println!("WASD/arrow swap:  {}", onoff(f.wasd_swap));
                println!("Mac mode:         {}", onoff(f.mac_mode));
                println!("Windows key lock: {}", onoff(f.win_lock));
                println!("Key rollover:     {}", if f.nkro { "all keys (NKRO)" } else { "6 keys" });
                Ok(())
            }
            FeaturesCmd::Set { wasd_swap, mac, win_lock, nkro } => {
                caps.require(caps.features, "Feature switches")?;
                let mut f = adv::get_features(kb)?;
                f.wasd_swap = wasd_swap.unwrap_or(f.wasd_swap);
                f.mac_mode = mac.unwrap_or(f.mac_mode);
                f.win_lock = win_lock.unwrap_or(f.win_lock);
                f.nkro = nkro.unwrap_or(f.nkro);
                adv::set_features(kb, &f)?;
                run(c, Cmd::Features { action: Some(FeaturesCmd::Show) })
            }
        },
        Cmd::Backup { file } => backup(c, &file),
        Cmd::Restore { file } => restore(c, &file),
        Cmd::Raw { bytes, write } => {
            let req: Vec<u8> = bytes
                .iter()
                .map(|b| parse_hex(b).and_then(|v| u8::try_from(v).context("byte > 0xFF")))
                .collect::<Result<_>>()?;
            if req.is_empty() {
                bail!("no bytes given");
            }
            proto::check_raw_safety(&req)?;
            if !proto::is_read_request(&req) && !write {
                bail!("this request may change settings; add --write to send it");
            }
            let r = kb.xfer(&req)?;
            println!("{}", r.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" "));
            Ok(())
        }
    }
}

// ---------------------------------------------------------------- listings

fn list_switches() {
    println!("ID  travel  RT max  name");
    for t in switches::TYPES {
        let note = if switches::is_safe_to_write(t.id) {
            ""
        } else {
            "  [BLOCKED on HE 1.01: firmware bug causes dead keys]"
        };
        println!("{:>2}  {:>4.2}mm  {:>4.2}mm  {}{}", t.id, t.travel_max, t.rt_max, t.name, note);
    }
}

fn print_key_rows(prefix: &str, fmt: impl Fn(&km::PhysicalKey) -> String) {
    for r in 0..ROWS as u8 {
        let row: Vec<String> = km::LAYOUT.iter().filter(|k| k.row == r).map(&fmt).collect();
        println!("{prefix}{}", row.join("  "));
    }
}

fn list_keys() {
    print_key_rows("", |k| format!("{}={},{}", k.label, k.row, k.col));
}

fn list_effects() {
    println!(" ID  name                 colour speed  what it looks like");
    for e in lt::EFFECTS {
        let name = serde_json::to_value(e.effect).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default();
        println!(
            "{:>3}  {name:<20} {:<6} {:<6} {}",
            e.id,
            if e.uses_color { "yes" } else { "-" },
            if e.uses_speed { "yes" } else { "-" },
            e.looks_like
        );
    }
}

fn list_codes(filter: Option<&str>) {
    let f = filter.map(str::to_ascii_lowercase);
    for k in km::KEYCODES {
        if let Some(f) = &f
            && !k.name.to_ascii_lowercase().contains(f)
            && !k.desc.to_ascii_lowercase().contains(f)
        {
            continue;
        }
        println!("{:#06X}  {:<20} {:?}: {}", k.code, k.name, k.group, k.desc);
    }
}

fn summarize_types(types: &[u8]) {
    let mut ids: Vec<u8> = (0..KEYS).filter(|&i| is_physical(i / COLS, i % COLS)).map(|i| types[i]).collect();
    let all = ids.clone();
    ids.sort_unstable();
    ids.dedup();
    for id in ids {
        let n = all.iter().filter(|&&t| t == id).count();
        let desc = switches::get(id)
            .map_or("unknown type".to_string(), |s| format!("{} (travel up to {:.2} mm)", s.name, s.travel_max));
        println!("  type {id}: {n} keys — {desc}");
    }
}

// ---------------------------------------------------------------- info

fn info(c: &mut Ctx) -> Result<()> {
    let kb = &mut c.kb;
    println!("Device:           {}", kb.product);
    println!("Firmware:         HE {} / VIA protocol {} (writes {})", c.he, proto::via_protocol(kb)?,
        if c.caps.verified_on == "unknown" { "BLOCKED: unverified firmware" } else { "allowed" });
    let up = proto::uptime_ms(kb)? / 1000;
    println!("Uptime:           {}h {:02}m {:02}s", up / 3600, up / 60 % 60, up % 60);
    let layer = km::get_active_layer(kb)?;
    println!("Active layers:    {}", layer.base.map_or("unknown".into(), |l| l.name().to_string()));
    let f = adv::get_features(kb)?;
    println!("Features:         WASD swap {}, Mac mode {}, Win lock {}, {}", onoff(f.wasd_swap), onoff(f.mac_mode),
        onoff(f.win_lock), if f.nkro { "NKRO" } else { "6KRO" });
    println!("Competitive mode: {}   False-touch prevention: {}", onoff(perf::get_competitive_mode(kb)?.on),
        onoff(perf::get_false_touch_prevention(kb)?.on));
    let d = proto::get_deadzone(kb)?;
    println!("Deadzone:         top {:.2} mm, bottom {:.2} mm", d.top, d.bottom);
    let cal = proto::calibration_status(kb)?;
    let phys = km::LAYOUT.len();
    let done = km::LAYOUT.iter().filter(|k| cal[proto::key_index(k.row as usize, k.col as usize)] != 0).count();
    println!("Calibrated:       {done}/{phys} keys");
    let li = lt::get_light_info(kb)?;
    let ename = li.effect.info().map_or(format!("effect {}", li.effect.id()), |i| i.web_label.to_string());
    println!("Lighting:         {ename}, brightness {}%, speed {}%, colour {}", lt::brightness_percent(li.brightness),
        lt::speed_percent(li.speed), li.color);
    let u = adv::get_advanced_usage(kb)?;
    println!("Advanced keys:    {}/{} used (DKS {}, hold/tap {}, toggle {}, pairs {})", u.total(), adv::MAX_ADVANCED_KEYS,
        u.dks_slots.len(), u.mt_slots.len(), u.tgl_slots.len(), u.pair_slots.len());
    println!("Switch types:");
    summarize_types(&proto::get_switch_types(kb)?);
    Ok(())
}

// ---------------------------------------------------------------- travel

fn set_actuation(kb: &mut Keyboard, mm: f32, keys: &KeyArgs, force: bool) -> Result<()> {
    keys.require()?;
    let types = proto::get_switch_types(kb)?;
    for (r, c) in keys.targets() {
        let t = types[proto::key_index(r as usize, c as usize)];
        let (max, _) = switch_limits(t);
        if !force && !(switches::TRAVEL_MIN..=max).contains(&mm) {
            bail!(
                "{mm} mm is outside {:.2}-{max:.2} mm for {} (switch type {t}). If your switches are longer, \
                 change the type with `madctl switch set`, or use --force",
                switches::TRAVEL_MIN,
                key_name(r, c)
            );
        }
    }
    if keys.all {
        let mut all = proto::get_actuation_all(kb)?;
        for (r, c) in keys.targets() {
            all[proto::key_index(r as usize, c as usize)] = mm;
        }
        proto::set_actuation_all(kb, &all)?;
        println!("Set all {} keys to {mm:.2} mm", km::LAYOUT.len());
    } else {
        for (r, c) in keys.targets() {
            proto::set_actuation(kb, r, c, mm)?;
            println!("{}: {:.2} mm", key_name(r, c), proto::get_actuation(kb, r, c)?);
        }
    }
    Ok(())
}

fn set_rt(kb: &mut Keyboard, press: Option<f32>, release: Option<f32>, enable: Option<bool>, keys: &KeyArgs, force: bool) -> Result<()> {
    keys.require()?;
    let types = proto::get_switch_types(kb)?;
    let mut all = proto::get_rt_all(kb)?;
    let comp = perf::get_competitive_mode(kb)?.on;
    for (r, c) in keys.targets() {
        let i = proto::key_index(r as usize, c as usize);
        let lim = perf::TravelLimits::for_switch(types[i], comp);
        let e = &mut all[i];
        e.press = press.unwrap_or(e.press);
        e.release = release.unwrap_or(e.release);
        e.on = enable.unwrap_or(e.on);
        for v in [e.press, e.release] {
            if !force && !(lim.rt_min..=lim.rt_cap()).contains(&v) {
                bail!(
                    "{v} mm is outside {:.2}-{:.2} mm for {} (0.01 mm needs Competitive mode; use --force to skip)",
                    lim.rt_min,
                    lim.rt_cap(),
                    key_name(r, c)
                );
            }
        }
    }
    if keys.all {
        proto::set_rt_all(kb, &all)?;
        println!("Rapid trigger updated on all {} keys", km::LAYOUT.len());
    } else {
        for (r, c) in keys.targets() {
            proto::set_rt(kb, r, c, &all[proto::key_index(r as usize, c as usize)])?;
            let b = proto::get_rt(kb, r, c)?;
            println!("{}: {} re-press {:.2} mm release {:.2} mm", key_name(r, c), onoff(b.on), b.press, b.release);
        }
    }
    Ok(())
}

fn set_switch(kb: &mut Keyboard, id: u8, keys: &KeyArgs) -> Result<()> {
    keys.require()?;
    let t = switches::check_writable(id)?;
    // one config session for all chosen keys; --all = the 61 real keys only
    let batch: Vec<(u8, u8, u8)> = keys.targets().into_iter().map(|(r, c)| (r, c, id)).collect();
    proto::set_switch_types(kb, &batch)?;
    let now = proto::get_switch_types(kb)?;
    if !keys.targets().iter().all(|&(r, c)| now[proto::key_index(r as usize, c as usize)] == id) {
        bail!("keyboard did not keep switch type {id}; firmware may not support it");
    }
    println!("Switch type set to {id}: {} (travel up to {:.2} mm)", t.name, t.travel_max);
    println!("Run `madctl calibrate` next so the new travel range is measured.");
    Ok(())
}

fn calibrate(kb: &mut Keyboard) -> Result<()> {
    println!("Calibration: after it starts, press EVERY key slowly all the way down once.");
    println!("Press Enter to start.");
    std::io::stdin().lock().read_line(&mut String::new())?;
    proto::calibration_start(kb)?;
    println!("Calibrating... press every key fully, then press Enter to finish.");
    let done = enter_flag();
    let mut max_depth = vec![0f32; KEYS];
    let phys = km::LAYOUT.len();
    while !done.load(Ordering::SeqCst) {
        let live = proto::live(kb)?;
        for (m, k) in max_depth.iter_mut().zip(&live) {
            *m = m.max(k.depth);
        }
        let pressed = km::LAYOUT.iter().filter(|k| max_depth[proto::key_index(k.row as usize, k.col as usize)] > 0.5).count();
        print!("\r  keys pressed so far: {pressed:>2}/{phys}   ");
        std::io::stdout().flush()?;
        std::thread::sleep(Duration::from_millis(perf::CALIBRATION_POLL_MS));
    }
    proto::calibration_finish(kb)?;
    let missed: Vec<String> = km::LAYOUT
        .iter()
        .filter(|k| max_depth[proto::key_index(k.row as usize, k.col as usize)] <= 0.5)
        .map(|k| k.label.to_string())
        .collect();
    println!("\nCalibration finished and saved by the keyboard.");
    if !missed.is_empty() {
        println!("Not pressed during calibration: {}", missed.join(", "));
    }
    Ok(())
}

fn watch(kb: &mut Keyboard, keys: &KeyArgs, seconds: Option<u64>) -> Result<()> {
    let only: Vec<usize> = keys.keys.iter().map(|&(r, c)| proto::key_index(r as usize, c as usize)).collect();
    let stop = match seconds {
        Some(s) => {
            println!("Recording for {s} s. Keep hands off at the start, then press keys slowly all the way down.");
            Arc::new(AtomicBool::new(false))
        }
        None => {
            println!("Live key depth. Press keys; press Enter to stop.");
            enter_flag()
        }
    };
    let deadline = seconds.map(|s| Instant::now() + Duration::from_secs(s));
    let mut max_depth = vec![0f32; KEYS];
    let mut rest: Option<Vec<u16>> = None;
    let mut far = [0u16; KEYS]; // sensor value furthest from rest
    let start = Instant::now();
    let mut frames = 0u32;
    while !stop.load(Ordering::SeqCst) && deadline.is_none_or(|d| Instant::now() < d) {
        let live = proto::live(kb)?;
        frames += 1;
        let rest_v = rest.get_or_insert_with(|| live.iter().map(|k| k.adc).collect());
        let mut line = String::new();
        for (i, k) in live.iter().enumerate() {
            if !only.is_empty() && !only.contains(&i) {
                continue;
            }
            max_depth[i] = max_depth[i].max(k.depth);
            if k.adc.abs_diff(rest_v[i]) > far[i].abs_diff(rest_v[i]) || far[i] == 0 {
                far[i] = k.adc;
            }
            if k.depth >= 0.05 || !only.is_empty() {
                let (r, c) = ((i / COLS) as u8, (i % COLS) as u8);
                line += &format!("[{} {r},{c}] {:.2}mm  ", key_name(r, c), k.depth);
            }
        }
        print!("\r{line:<110}");
        std::io::stdout().flush()?;
    }
    let Some(rest) = rest else {
        println!("\nNo sensor frames captured.");
        return Ok(());
    };
    let elapsed = start.elapsed().as_secs_f32().max(1e-6);
    let hz = frames as f32 / elapsed;
    println!("\n\nPer key ({hz:.0} full scans/s). 'sensor swing' = raw sensor change from rest to the deepest press:");
    println!("  {:<12} {:>9} {:>10} {:>12} {:>13}", "key", "depth mm", "sensor rest", "sensor deepest", "sensor swing");
    for (i, d) in max_depth.iter().enumerate() {
        let shown = if only.is_empty() { *d > 0.0 } else { only.contains(&i) };
        if shown && i < rest.len() {
            let (r, c) = ((i / COLS) as u8, (i % COLS) as u8);
            println!("  {:<12} {:>9.2} {:>10} {:>12} {:>13}", format!("{} ({r},{c})", key_name(r, c)), d, rest[i], far[i], far[i].abs_diff(rest[i]));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- lighting

fn light(c: &mut Ctx, cmd: LightCmd) -> Result<()> {
    let (kb, caps) = (&mut c.kb, c.caps);
    match cmd {
        LightCmd::Show => {
            let li = lt::get_light_info(kb)?;
            match li.effect.info() {
                Some(i) => println!("Effect:     {} ({}) — {}", i.web_label, i.id, i.looks_like),
                None => println!("Effect:     unknown id {}", li.effect.id()),
            }
            println!("Brightness: {}%", lt::brightness_percent(li.brightness));
            println!("Speed:      {}%", lt::speed_percent(li.speed));
            println!("Colour:     {}", li.color);
            if lt::get_lighting_locked(kb)? {
                println!("Note: the keyboard reports lighting as locked (the web app greys it out).");
            }
            Ok(())
        }
        LightCmd::Effects => unreachable!(),
        LightCmd::Set { effect, brightness, speed, color } => {
            caps.require(caps.lighting, "Lighting")?;
            let mut li = lt::get_light_info(kb)?;
            if let Some(e) = effect {
                li.effect = e;
            }
            if let Some(p) = brightness {
                li.brightness = lt::brightness_from_percent(p)?;
                if p >= lt::BRIGHTNESS_WARN_PERCENT {
                    eprintln!("note: the web app warns that {}% brightness and above may cause missed key presses", lt::BRIGHTNESS_WARN_PERCENT);
                }
            }
            if let Some(p) = speed {
                li.speed = lt::speed_from_percent(p)?;
            }
            if let Some(col) = color {
                li.color = col;
            }
            li.validate()?;
            lt::set_light_info(kb, &li)?;
            light(c, LightCmd::Show)
        }
        LightCmd::Colors => {
            let cc = lt::get_custom_colors(kb)?;
            let flat: Vec<lt::Rgb> = cc.rows.iter().flatten().copied().collect();
            print_grid("Per-key colours (Custom effect):", &flat, |x| x.to_string()[1..].to_string());
            Ok(())
        }
        LightCmd::Paint { color, keys } => {
            caps.require(caps.custom_colors, "Per-key colours")?;
            keys.require()?;
            let mut cc = lt::get_custom_colors(kb)?;
            for (r, col) in keys.targets() {
                cc.rows[r as usize][col as usize] = color;
            }
            lt::set_custom_colors(kb, &cc)?;
            lt::save_custom_colors(kb)?;
            println!("Painted {} keys {color} and saved. Use `madctl light set --effect custom` to show them.", keys.targets().len());
            Ok(())
        }
    }
}

// ---------------------------------------------------------------- keymap & macros

fn keymap(c: &mut Ctx, cmd: KeymapCmd) -> Result<()> {
    let (kb, caps) = (&mut c.kb, c.caps);
    match cmd {
        KeymapCmd::Show { layer } => {
            let l = km::Layer::from_index(layer)?;
            let codes = km::get_keymap_layer(kb, l)?;
            println!("Layer {layer}: {} (web app: {})", l.name(), l.web_label());
            print_key_rows("  ", |k| format!("{}={}", k.label, km::describe(codes[proto::key_index(k.row as usize, k.col as usize)])));
            Ok(())
        }
        KeymapCmd::Set { layer, key: (r, col), code } => {
            caps.require(caps.keymap, "Keymap")?;
            let l = km::Layer::from_index(layer)?;
            let code = km::parse_keycode(&code)?;
            km::check_writable(code)?;
            km::set_key(kb, l, r, col, code)?;
            println!("{} on {}: {}", key_name(r, col), l.name(), km::describe(km::get_key(kb, l, r, col)?));
            Ok(())
        }
        KeymapCmd::Reset { layer, key: (r, col) } => {
            caps.require(caps.keymap, "Keymap")?;
            let l = km::Layer::from_index(layer)?;
            let code = km::reset_key(kb, l, r, col)?;
            println!("{} on {} reset to {}", key_name(r, col), l.name(), km::describe(code));
            Ok(())
        }
        KeymapCmd::Codes { .. } => unreachable!(),
    }
}

fn parse_macro_steps(tokens: &[String]) -> Result<Vec<km::MacroStep>> {
    tokens
        .iter()
        .map(|t| {
            let (press, rest) = match t.chars().next() {
                Some('+') => (true, &t[1..]),
                Some('-') => (false, &t[1..]),
                _ => bail!("step {t:?} must start with + (press) or - (release)"),
            };
            let (name, ms) = match rest.split_once('@') {
                Some((n, ms)) => (n, ms.parse::<u16>().with_context(|| format!("bad delay in {t:?}"))?),
                None => (rest, km::MACRO_DELAY_DEFAULT_MS),
            };
            let code = km::parse_keycode(name)?;
            if code > 0xFF {
                bail!("{name} is not a basic key; macros can only press basic keys");
            }
            if !(km::MACRO_DELAY_MIN_MS..=km::MACRO_DELAY_MAX_MS).contains(&ms) {
                bail!("delay {ms} ms out of range {}-{}", km::MACRO_DELAY_MIN_MS, km::MACRO_DELAY_MAX_MS);
            }
            Ok(km::MacroStep { key: code as u8, press, delay_ms: ms })
        })
        .collect()
}

fn macros(c: &mut Ctx, cmd: MacroCmd) -> Result<()> {
    let (kb, caps) = (&mut c.kb, c.caps);
    match cmd {
        MacroCmd::Show => {
            let m = km::get_macros(kb)?;
            println!("{} macro slots, {} bytes of macro memory", m.count, m.buffer_size);
            for (i, acts) in m.macros.iter().enumerate().take(km::MACRO_SLOTS_UI) {
                if acts.is_empty() {
                    continue;
                }
                let text = match km::actions_to_steps(acts) {
                    Ok(steps) => steps
                        .iter()
                        .map(|s| format!("{}{}@{}", if s.press { '+' } else { '-' }, km::describe(s.key as u16), s.delay_ms))
                        .collect::<Vec<_>>()
                        .join(" "),
                    Err(_) => format!("{acts:?}"),
                };
                println!("  M{}: {text}", i + 1);
            }
            Ok(())
        }
        MacroCmd::Set { slot, steps } => {
            caps.require(caps.macros, "Macros")?;
            check_macro_slot(slot)?;
            let steps = parse_macro_steps(&steps)?;
            km::set_macro(kb, slot - 1, &km::steps_to_actions(&steps))?;
            println!("M{slot} saved ({} steps). Bind it with `madctl keymap set <layer> <key> M{slot}`.", steps.len());
            Ok(())
        }
        MacroCmd::Clear { slot } => {
            caps.require(caps.macros, "Macros")?;
            check_macro_slot(slot)?;
            km::set_macro(kb, slot - 1, &[])?;
            println!("M{slot} cleared");
            Ok(())
        }
    }
}

fn check_macro_slot(slot: usize) -> Result<()> {
    if !(1..=km::MACRO_SLOTS_UI).contains(&slot) {
        bail!("macro slot must be 1-{}", km::MACRO_SLOTS_UI);
    }
    Ok(())
}

// ---------------------------------------------------------------- advanced keys

fn parse_dks_event(s: &str) -> Result<adv::DksEvent> {
    Ok(match s.trim().to_ascii_lowercase().as_str() {
        "none" | "-" | "" => adv::DksEvent::None,
        "tap" => adv::DksEvent::Tap,
        "hold2" => adv::DksEvent::HoldUntil(2),
        "hold3" => adv::DksEvent::HoldUntil(3),
        "hold4" => adv::DksEvent::HoldUntil(4),
        other => bail!("unknown DKS action {other:?} (none|tap|hold2|hold3|hold4)"),
    })
}

fn describe_dks_event(e: adv::DksEvent) -> String {
    match e {
        adv::DksEvent::None => "-".into(),
        adv::DksEvent::Tap => "tap".into(),
        adv::DksEvent::HoldUntil(p) => format!("hold→{p}"),
    }
}

fn pair_mode(s: &str) -> Result<adv::PairMode> {
    Ok(match s.to_ascii_lowercase().as_str() {
        "rs" | "rappy-snappy" => adv::PairMode::RappySnappy,
        "socd-last" => adv::PairMode::SocdLastInput,
        "socd-first-key" => adv::PairMode::SocdKey1Wins,
        "socd-second-key" => adv::PairMode::SocdKey2Wins,
        "socd-neutral" => adv::PairMode::SocdNeutral,
        _ => bail!("mode must be rs, socd-last, socd-first-key, socd-second-key or socd-neutral"),
    })
}

fn pair_mode_text(m: adv::PairMode) -> &'static str {
    match m {
        adv::PairMode::None => "unused",
        adv::PairMode::RappySnappy => "Rappy Snappy (deeper key wins)",
        adv::PairMode::SocdLastInput => "SOCD: last pressed wins",
        adv::PairMode::SocdKey1Wins => "SOCD: first key always wins",
        adv::PairMode::SocdKey2Wins => "SOCD: second key always wins",
        adv::PairMode::SocdNeutral => "SOCD: both held = neither",
        adv::PairMode::Oks => "OKS",
    }
}

fn advanced(c: &mut Ctx, cmd: AdvancedCmd) -> Result<()> {
    let (kb, caps) = (&mut c.kb, c.caps);
    match cmd {
        AdvancedCmd::Show => {
            let keymap = adv::read_keymap(kb)?;
            let bindings = adv::find_advanced_bindings(&keymap);
            let pairs = adv::get_key_pairs(kb)?;
            let used_pairs = pairs.iter().filter(|p| p.mode != adv::PairMode::None).count();
            println!("Advanced keys used: {}/{}", bindings.len() + used_pairs, adv::MAX_ADVANCED_KEYS);
            for b in &bindings {
                let layer = km::Layer::from_index(b.layer)?.name();
                let what = match b.target {
                    adv::AdvancedRef::Dks(s) => {
                        let d = adv::get_dks(kb, s)?;
                        let parts: Vec<String> = d
                            .bindings
                            .iter()
                            .filter(|x| x.keycode != 0)
                            .map(|x| {
                                let ev: Vec<String> = x.events().iter().map(|e| describe_dks_event(*e)).collect();
                                format!("{}[{}]", km::describe(x.keycode), ev.join(","))
                            })
                            .collect();
                        format!("DKS slot {s}: {}", parts.join(" "))
                    }
                    adv::AdvancedRef::Mt(s) => {
                        let m = adv::get_mt(kb, s)?;
                        format!("hold/tap slot {s}: tap {} hold {} after {} ms", km::describe(m.tap), km::describe(m.hold), m.hold_ms)
                    }
                    adv::AdvancedRef::Tgl(s) => format!("toggle slot {s}: {}", km::describe(adv::get_tgl(kb, s)?.key)),
                };
                println!("  {} on {layer}: {what}", key_name(b.row, b.col));
            }
            for (i, p) in pairs.iter().enumerate() {
                if p.mode != adv::PairMode::None {
                    println!(
                        "  pair slot {i}: {} + {} — {}, travel {:.2} mm, rapid trigger {}",
                        key_name(p.key1.0, p.key1.1),
                        key_name(p.key2.0, p.key2.1),
                        pair_mode_text(p.mode),
                        p.travel_mm,
                        onoff(p.rapid_trigger)
                    );
                }
            }
            Ok(())
        }
        AdvancedCmd::Mt { layer, key: (r, col), tap, hold, ms } => {
            caps.require(caps.tap_dance, "Hold/tap")?;
            let mt = adv::HoldTap { tap: km::parse_keycode(&tap)?, hold: km::parse_keycode(&hold)?, hold_ms: ms };
            let slot = adv::bind_mt(kb, layer, r, col, &mt)?;
            println!("{}: hold/tap in slot {slot}", key_name(r, col));
            Ok(())
        }
        AdvancedCmd::Tgl { layer, key: (r, col), send } => {
            caps.require(caps.tap_dance, "Toggle")?;
            let slot = adv::bind_tgl(kb, layer, r, col, &adv::Toggle { key: km::parse_keycode(&send)? })?;
            println!("{}: toggle in slot {slot}", key_name(r, col));
            Ok(())
        }
        AdvancedCmd::Dks { layer, key: (r, col), binds } => {
            caps.require(caps.dks, "DKS")?;
            if binds.len() > 4 {
                bail!("DKS holds at most 4 keys");
            }
            let mut d = adv::Dks::default();
            for (i, b) in binds.iter().enumerate() {
                let (k, evs) = b.split_once(':').context("DKS bind must look like KEY:tap,none,none,tap")?;
                let evs: Vec<adv::DksEvent> = evs.split(',').map(parse_dks_event).collect::<Result<_>>()?;
                let evs: [adv::DksEvent; 4] = evs.try_into().map_err(|_| anyhow::anyhow!("give exactly 4 points in {b:?}"))?;
                d.bindings[i] = adv::DksBinding::from_events(km::parse_keycode(k)?, evs)?;
            }
            let slot = adv::bind_dks(kb, layer, r, col, &d)?;
            println!("{}: DKS in slot {slot}", key_name(r, col));
            Ok(())
        }
        AdvancedCmd::Pair { mode, key1, key2, travel, rt } => {
            caps.require(caps.key_pairs, "Rappy Snappy / SOCD")?;
            let p = adv::KeyPair {
                mode: pair_mode(&mode)?,
                travel_mm: travel,
                follow_global: true,
                rapid_trigger: rt,
                key1,
                key2,
                layer: 0,
            };
            let slot = adv::add_key_pair(kb, &p)?;
            println!("Pair saved in slot {slot}: {}", pair_mode_text(p.mode));
            Ok(())
        }
        AdvancedCmd::PairClear { slot } => {
            caps.require(caps.key_pairs, "Rappy Snappy / SOCD")?;
            adv::clear_key_pair(kb, slot)?;
            println!("Pair slot {slot} cleared");
            Ok(())
        }
        AdvancedCmd::Unbind { layer, key: (r, col), code } => {
            caps.require(caps.keymap, "Keymap")?;
            let lay = km::Layer::from_index(layer)?;
            let restore = match code {
                Some(s) => km::parse_keycode(&s)?,
                None => km::physical_key(r, col)
                    .and_then(|k| k.defaults[lay as usize])
                    .context("no factory binding known for this key; pass --code")?,
            };
            adv::unbind_key(kb, layer, r, col, restore)?;
            println!("{}: back to {}", key_name(r, col), km::describe(restore));
            Ok(())
        }
    }
}

// ---------------------------------------------------------------- backup / restore

fn backup(c: &mut Ctx, file: &str) -> Result<()> {
    let b = madctl::backup::read_all(&mut c.kb)?;
    std::fs::write(file, serde_json::to_string_pretty(&b)?).with_context(|| format!("writing {file}"))?;
    println!("Saved all settings to {file}");
    Ok(())
}

fn restore(c: &mut Ctx, file: &str) -> Result<()> {
    let b: madctl::backup::Backup =
        serde_json::from_str(&std::fs::read_to_string(file).with_context(|| format!("reading {file}"))?)?;
    for line in madctl::backup::write_all(&mut c.kb, &c.caps, &b)? {
        println!("{line}");
    }
    Ok(())
}

// ---------------------------------------------------------------- board health (Custom v2.11+)

fn temp_status_label(temp_c: f32) -> &'static str {
    if temp_c < 42.0 {
        "Cool"
    } else if temp_c < 55.0 {
        "Normal"
    } else if temp_c < 68.0 {
        "Warm"
    } else {
        "Hot"
    }
}

fn rail_status_label(brownout_active: bool) -> &'static str {
    if brownout_active {
        "LOW POWER — dimming RGB"
    } else {
        "Healthy"
    }
}

fn format_commas(n: u64) -> String {
    let s = n.to_string();
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, &b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(b as char);
    }
    out
}

fn format_scan_hz(hz: Option<f64>) -> String {
    match hz {
        Some(v) if v.is_finite() && v > 0.0 => format!("~{} Hz", format_commas(v.round() as u64)),
        _ => "unavailable".to_string(),
    }
}

fn print_health_block(product: &str, h: &libhmk::BoardHealth, scan_hz: Option<f64>) {
    let temp = h.temp_c();
    println!("Device:               {product}");
    println!("Chip Temperature:     {temp:.1} °C ({})", temp_status_label(temp));
    println!(
        "3.3V Power Rail:      {:.3} V ({} mV) — {}",
        h.vdda_v(),
        h.vdda_mv,
        rail_status_label(h.brownout_active)
    );
    println!("CPU Clock:            {} MHz", h.sysclk_mhz);
    println!(
        "Live Board Scan Rate: {} (measured over 250 ms)",
        format_scan_hz(scan_hz)
    );
    println!("Raw PCB Monitor Pins: PB0={}, PA4={}", h.pb0_adc, h.pa4_adc);
    if let Some(ext) = h.ext {
        let sof_state = if ext.sof_locked_now() {
            format!(
                "Locked ({} µs scan->USB, {:.1} µs jitter)",
                ext.scan_to_usb_us,
                ext.sof_jitter_us()
            )
        } else {
            format!("Unlocked ({:.1} µs jitter)", ext.sof_jitter_us())
        };
        println!("USB 8K SOF Lock:      {sof_state}");
        println!(
            "Session Min 3.3V:     {:.3} V ({} mV) · PVM trips: {} · VDDA gain: {:.4}x",
            ext.min_vdda_v(),
            ext.min_vdda_mv,
            ext.pvm_brownout_count,
            ext.vdda_scale()
        );
        println!(
            "Wear-Leveling / Temp: {} erases · NdFeB span comp: {:+} ppm · Active T2 muxes: {}/{}",
            ext.wl_erase_count,
            ext.thermal_span_ppm,
            ext.active_prio_muxes,
            libhmk::PERF_MAX_PRIORITY_MUXES
        );
        if ext.tournament_active() {
            println!("Compliance Mode:      Tournament Safe ACTIVE (1:1 input enforced)");
        }
        if ext.magnetic_anomaly() {
            println!("WARNING:              Magnetic anomaly detected during boot calibration!");
        }
        if ext.wl_ram_fallback() {
            println!("WARNING:              Wear-leveling in RAM-only fallback (low-voltage protection)");
        }
    }
}

fn health(watch: bool) -> Result<()> {
    let dev = match libhmk::LibhmkDevice::open() {
        Ok(d) => d,
        Err(err) => {
            match iap::detect_usb_mode() {
                iap::UsbMode::StockHe101 => bail!(
                    "Keyboard is currently running Stock HE 1.01 firmware (373B:1122).\n\
                     Live board health telemetry requires Custom libhmk firmware v2.11+ (373B:1123)."
                ),
                mode @ (iap::UsbMode::DuckBreadIap | iap::UsbMode::ArteryDfu) => bail!(
                    "Keyboard is in bootloader mode ({}).\n\
                     Reboot or flash Custom libhmk firmware v2.11+ to read board health.",
                    mode.label()
                ),
                iap::UsbMode::Disconnected => bail!(
                    "No MAD60 HE V2 keyboard detected. Check the USB cable and try again."
                ),
                iap::UsbMode::CustomLibhmk => {
                    return Err(err).context("opening Custom libhmk keyboard (373B:1123)");
                }
            }
        }
    };

    let Some((h, scan_hz)) = dev.measure_health(250)? else {
        println!("Board health telemetry is not supported by this firmware (<= v2.10).");
        println!("Update to Custom libhmk firmware v2.11+ for live chip temperature, 3.3V rail, and scan speed telemetry.");
        return Ok(());
    };

    if !watch {
        print_health_block(&dev.product, &h, scan_hz);
        return Ok(());
    }

    println!("Live board health for {} — updating every 1 s (press Ctrl+C to stop)", dev.product);
    let started = Instant::now();
    let print_tick = |elapsed_s: u64, sample: &libhmk::BoardHealth, hz: Option<f64>| {
        let temp = sample.temp_c();
        println!(
            "[{:02}:{:02}] Temp: {:4.1} °C ({:<6}) | 3.3V: {:.3} V ({} mV, {}) | CPU: {} MHz | Scan: {} | PCB: PB0={}, PA4={}",
            elapsed_s / 60,
            elapsed_s % 60,
            temp,
            temp_status_label(temp),
            sample.vdda_v(),
            sample.vdda_mv,
            rail_status_label(sample.brownout_active),
            sample.sysclk_mhz,
            format_scan_hz(hz),
            sample.pb0_adc,
            sample.pa4_adc,
        );
    };
    print_tick(0, &h, scan_hz);
    let _ = std::io::stdout().flush();

    loop {
        let tick_start = Instant::now();
        std::thread::sleep(Duration::from_millis(750));
        let Some((sample, hz)) = dev.measure_health(250)? else {
            bail!("firmware stopped reporting 0xEE board health telemetry");
        };
        print_tick(started.elapsed().as_secs(), &sample, hz);
        let _ = std::io::stdout().flush();
        if let Some(rem) = Duration::from_secs(1).checked_sub(tick_start.elapsed()) {
            std::thread::sleep(rem);
        }
    }
}
