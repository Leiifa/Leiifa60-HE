//! STRICTLY READ-ONLY live Hall-effect ADC vs `distance_lut` curve sampler
//! for Custom `libhmk` firmware (`373B:1123`).
//!
//! Zero flash, write, recalibrate, or reboot commands exist in this binary.
//! It only reads `CMD_FIRMWARE_VERSION`, `CMD_GET_KEY_CALIBRATION` (optional),
//! and `CMD_ANALOG_INFO` (`0x05`) over Raw HID.
//!
//! Usage:
//!   cargo run --example measure_hall_curve -- --key W
//!   cargo run --example measure_hall_curve -- --key L --travel-mm 3.4 --seconds 15
//!   cargo run --example measure_hall_curve -- --key Z --travel-mm 4.0 --csv z_curve.csv

use anyhow::{Context, Result, bail};
use clap::Parser;
use madctl::features::keymap::LAYOUT;
use madctl::libhmk::{LibhmkDevice, NUM_KEYS, dist_to_mm_for};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Parser, Debug)]
#[command(
    name = "measure_hall_curve",
    about = "Read-only live Hall ADC vs distance_lut curve recorder for MAD60 HE V2 (libhmk 373B:1123)"
)]
struct Args {
    /// Target key label (e.g. W, L, Z, Space, LShift, "'") or 0-based index (0..60).
    #[arg(short, long, default_value = "W")]
    key: String,

    /// Recording duration in seconds after baseline capture.
    #[arg(short, long, default_value_t = 12)]
    seconds: u64,

    /// Nominal total physical travel of the installed switch in mm (3.4, 3.5, or 4.0).
    #[arg(long, default_value_t = 3.5)]
    travel_mm: f32,

    /// Hands-off baseline capture duration in milliseconds.
    #[arg(long, default_value_t = 1000)]
    rest_ms: u64,

    /// Optional CSV output path for all raw samples (time_ms,adc,delta,norm_pct,fw_dist,fw_mm).
    #[arg(long)]
    csv: Option<PathBuf>,
}

#[derive(Clone, Copy)]
struct Sample {
    t_ms: f64,
    adc: u16,
    dist: u8,
}

/// MAD60 HE V2 `512` Hall sensor rational curve (`research/firmware/switch-curves.json`).
struct RefCurve {
    label: &'static str,
    n: f64,
    a: f64,
    b: f64,
    c: f64,
    tmax_mm: f64,
}

impl RefCurve {
    fn norm_frac(&self, u: f64) -> f64 {
        let u = u.clamp(0.0, 1.0);
        let x = self.n * u;
        let mm = ((self.a * x) / (x + self.b) + self.c * x) * 0.005;
        (mm.min(self.tmax_mm)) / self.tmax_mm
    }
}

const REF_CURVES: [RefCurve; 3] = [
    RefCurve {
        label: "T3 Jade/Raptor (3.4mm)",
        n: 700.0,
        a: 858.7899780273438,
        b: 292.1942443847656,
        c: 0.11308586597442627,
        tmax_mm: 3.4,
    },
    RefCurve {
        label: "T4 Wanci Factory (3.5mm)",
        n: 700.0,
        a: 741.7924194335938,
        b: 174.38929748535156,
        c: 0.15390659868717194,
        tmax_mm: 3.5,
    },
    RefCurve {
        label: "T5 Amber (4.0mm)",
        n: 800.0,
        a: 776.3340454101562,
        b: 179.16392517089844,
        c: 0.20936433970928192,
        tmax_mm: 4.0,
    },
];

fn normalize_key_token(s: &str) -> String {
    s.trim()
        .to_ascii_lowercase()
        .replace(['-', '_', ' '], "")
}

fn resolve_key_index(spec: &str) -> Result<(usize, &'static str)> {
    if let Ok(idx) = spec.trim().parse::<usize>() {
        if idx < NUM_KEYS && idx < LAYOUT.len() {
            return Ok((idx, LAYOUT[idx].label));
        }
        bail!("key index {idx} out of range (0..{})", NUM_KEYS - 1);
    }

    let needle = normalize_key_token(spec);
    let canonical = match needle.as_str() {
        "spc" | "spacebar" => "space",
        "lshift" | "lsft" => "leftshift",
        "rshift" | "rsft" => "rightshift",
        "lctrl" | "lctl" => "leftctrl",
        "rctrl" | "rctl" => "rightctrl",
        "lalt" => "leftalt",
        "ralt" => "rightalt",
        "lwin" | "lgui" | "win" => "leftwin",
        "bksp" | "bspc" | "bs" => "backspace",
        "caps" => "capslock",
        "ent" | "return" => "enter",
        "quot" | "quote" | "apostrophe" => "'",
        "scln" | "semicolon" => ";",
        "bsls" | "backslash" => "\\",
        "slsh" | "slash" => "/",
        "comm" | "comma" => ",",
        "dot" | "period" => ".",
        other => other,
    };

    for (idx, key) in LAYOUT.iter().take(NUM_KEYS).enumerate() {
        if normalize_key_token(key.label) == canonical {
            return Ok((idx, key.label));
        }
    }

    bail!(
        "unknown key {spec:?}. Try a label like W, L, Z, Space, LShift, \"'\", or an index 0..{}",
        NUM_KEYS - 1
    );
}

fn render_bar(dist: u8, width: usize) -> String {
    let filled = ((dist as usize) * width + 127) / 255;
    let empty = width.saturating_sub(filled);
    format!("{}{}", "#".repeat(filled), "-".repeat(empty))
}

fn write_csv(
    path: &PathBuf,
    samples: &[Sample],
    rest_mean: f64,
    observed_span: f64,
    travel_mm: f32,
) -> Result<()> {
    let file = File::create(path).with_context(|| format!("creating CSV {}", path.display()))?;
    let mut w = BufWriter::new(file);
    writeln!(w, "time_ms,adc,delta_adc,norm_pct,fw_dist,fw_mm")?;
    for s in samples {
        let delta = (s.adc as f64) - rest_mean;
        let norm_pct = if observed_span > 1.0 {
            (100.0 * delta / observed_span).clamp(0.0, 100.0)
        } else {
            0.0
        };
        let fw_mm = dist_to_mm_for(s.dist, travel_mm);
        writeln!(
            w,
            "{:.2},{},{:.2},{:.3},{},{:.4}",
            s.t_ms, s.adc, delta, norm_pct, s.dist, fw_mm
        )?;
    }
    w.flush()?;
    Ok(())
}

fn main() -> Result<()> {
    let args = Args::parse();
    let (key_idx, key_label) = resolve_key_index(&args.key)?;

    println!("=== MAD60 HE V2 Read-Only Hall Curve Sampler (libhmk 373B:1123) ===");
    println!("Mode: STRICTLY READ-ONLY (zero flash/write/reboot commands)");

    let dev = LibhmkDevice::open()?;
    let fw_ver = dev.firmware_version()?;
    println!(
        "Connected: {} | FW: 0x{:04X} | Target key: [{:02}] {} (nominal {:.2} mm)",
        dev.product, fw_ver, key_idx, key_label, args.travel_mm
    );

    if let Some(cal_table) = dev.get_key_calibration()? {
        let c = cal_table[key_idx];
        println!(
            "Firmware calibration span for {}: live_span={} cnt | saved_span={} cnt",
            key_label, c.live_span, c.saved_span
        );
    }

    // 1. Hands-off rest baseline
    println!(
        "\n[1/2] Keep hands OFF the keyboard for {:.1} s (measuring rest baseline & noise)...",
        args.rest_ms as f64 / 1000.0
    );
    let mut rest_adcs: Vec<u16> = Vec::with_capacity(512);
    let mut rest_max_dist: u8 = 0;
    let t_rest = Instant::now();
    let rest_dur = Duration::from_millis(args.rest_ms.max(200));
    while t_rest.elapsed() < rest_dur {
        let snap = dev.analog_info_array()?;
        let (adc, dist) = snap[key_idx];
        rest_adcs.push(adc);
        if dist > rest_max_dist {
            rest_max_dist = dist;
        }
    }
    if rest_adcs.is_empty() {
        bail!("failed to read any baseline samples");
    }

    let rest_min = *rest_adcs.iter().min().unwrap_or(&0);
    let rest_max = *rest_adcs.iter().max().unwrap_or(&0);
    let rest_mean = rest_adcs.iter().map(|&v| v as f64).sum::<f64>() / rest_adcs.len() as f64;
    let rest_var = rest_adcs
        .iter()
        .map(|&v| {
            let d = v as f64 - rest_mean;
            d * d
        })
        .sum::<f64>()
        / rest_adcs.len() as f64;
    let rest_sd = rest_var.sqrt();
    println!(
        "Baseline ({} samples): mean={:.1} cnt | min={} | max={} | spread={} cnt | sd={:.2} cnt | max_rest_dist={}",
        rest_adcs.len(),
        rest_mean,
        rest_min,
        rest_max,
        rest_max.saturating_sub(rest_min),
        rest_sd,
        rest_max_dist
    );

    // 2. Slow press capture
    println!(
        "\n[2/2] Recording for {} s — press '{}' SLOWLY all the way to bottom-out and release (2-3 slow passes):",
        args.seconds, key_label
    );
    let mut samples: Vec<Sample> = Vec::with_capacity(4096);
    let mut peak_adc = rest_max;
    let mut peak_dist: u8 = 0;
    let t_start = Instant::now();
    let cap_dur = Duration::from_secs(args.seconds.max(1));
    let mut last_print = Instant::now() - Duration::from_secs(1);

    while t_start.elapsed() < cap_dur {
        let snap = dev.analog_info_array()?;
        let (adc, dist) = snap[key_idx];
        let t_ms = t_start.elapsed().as_secs_f64() * 1000.0;
        samples.push(Sample { t_ms, adc, dist });
        if adc > peak_adc {
            peak_adc = adc;
        }
        if dist > peak_dist {
            peak_dist = dist;
        }
        if last_print.elapsed() >= Duration::from_millis(80) {
            let delta = (adc as f64) - rest_mean;
            let fw_mm = dist_to_mm_for(dist, args.travel_mm);
            print!(
                "\r[{:4.1}s/{}s] ADC={:4} (d={:+6.1}) | dist={:3}/255 ({:4.2}mm) [{}] peak={:4}",
                t_ms / 1000.0,
                args.seconds,
                adc,
                delta,
                dist,
                fw_mm,
                render_bar(dist, 24),
                peak_adc
            );
            let _ = std::io::stdout().flush();
            last_print = Instant::now();
        }
    }
    println!("\n");

    let elapsed_s = t_start.elapsed().as_secs_f64().max(0.001);
    let observed_span = (peak_adc as f64) - rest_mean;
    println!(
        "Captured {} samples ({:.1} Hz) | rest={:.1} | peak={} | observed_span={:.1} cnt | peak_dist={}/255",
        samples.len(),
        samples.len() as f64 / elapsed_s,
        rest_mean,
        peak_adc,
        observed_span,
        peak_dist
    );

    if let Some(csv_path) = &args.csv {
        write_csv(csv_path, &samples, rest_mean, observed_span, args.travel_mm)?;
        println!("Saved raw samples CSV -> {}", csv_path.display());
    }

    if observed_span < 100.0 {
        println!(
            "\nObserved ADC swing ({:.1} cnt) is too small to summarize a full press curve. Try pressing '{}' all the way down.",
            observed_span, key_label
        );
        return Ok(());
    }

    // 3. Summarize ADC swing bins vs firmware distance_lut & reference 512 curves
    println!(
        "\nObserved ADC Swing vs Live Firmware Distance (nominal {:.2} mm) and Reference 512 Curves:",
        args.travel_mm
    );
    println!(
        "{:>6} {:>7} {:>6} | {:>7} {:>7} | {:>10} {:>10} {:>10}",
        "Swing%", "Delta", "Count", "FW d", "FW mm", "T3(3.4)d", "T4(3.5)d", "T5(4.0)d"
    );
    println!("{}", "-".repeat(79));

    let bins = [0usize, 5, 10, 15, 20, 30, 40, 50, 60, 70, 80, 90, 95, 100];
    let half_win = 2.0f64; // +/- 2% window around each bin center
    for &pct in &bins {
        let center = pct as f64;
        let matching: Vec<u8> = samples
            .iter()
            .filter_map(|s| {
                let p = 100.0 * ((s.adc as f64) - rest_mean) / observed_span;
                if (p - center).abs() <= half_win {
                    Some(s.dist)
                } else {
                    None
                }
            })
            .collect();

        let u = center / 100.0;
        let ref_d: Vec<f64> = REF_CURVES.iter().map(|c| 255.0 * c.norm_frac(u)).collect();
        let exp_delta = u * observed_span;

        if matching.is_empty() {
            println!(
                "{:5}% {:7.1} {:6} | {:>7} {:>7} | {:10.1} {:10.1} {:10.1}",
                pct, exp_delta, 0, "--", "--", ref_d[0], ref_d[1], ref_d[2]
            );
        } else {
            let avg_d = matching.iter().map(|&d| d as f64).sum::<f64>() / matching.len() as f64;
            let avg_mm = (avg_d / 255.0) * (args.travel_mm as f64);
            println!(
                "{:5}% {:7.1} {:6} | {:7.1} {:6.2}m | {:10.1} {:10.1} {:10.1}",
                pct,
                exp_delta,
                matching.len(),
                avg_d,
                avg_mm,
                ref_d[0],
                ref_d[1],
                ref_d[2]
            );
        }
    }

    // Report which reference curve is closest to the live firmware output
    println!("\nReference curve legend:");
    for c in &REF_CURVES {
        println!("  - {}", c.label);
    }

    Ok(())
}
