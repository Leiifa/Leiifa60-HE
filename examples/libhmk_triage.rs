//! Read-only live sensor stability & crosstalk triage for Custom `libhmk` (`373B:1123`).
//!
//! Usage:
//!   cargo run --example libhmk_triage -- rest [sweeps]
//!   cargo run --example libhmk_triage -- crosstalk [seconds]

use anyhow::Result;
use madctl::features::keymap::LAYOUT;
use madctl::libhmk::{LibhmkDevice, NUM_KEYS, dist_to_mm};
use std::env;
use std::time::{Duration, Instant};

// Hardware mux mapping from mad60he-v2/keyboard.json:
// (mux_ic 0..8, pin, mux_state 0..7) for each key index 0..60.
const MUX_PINS: [&str; 9] = ["PB1", "PC5", "PA0", "PA1", "PA2", "PA3", "PA5", "PA6", "PA7"];
const MUX_MATRIX: [[u8; 8]; 9] = [
    [0, 1, 15, 29, 42, 0, 54, 55],
    [30, 16, 2, 56, 17, 31, 3, 43],
    [32, 18, 4, 44, 19, 33, 5, 45],
    [34, 20, 6, 46, 21, 35, 7, 47],
    [0, 8, 22, 57, 0, 48, 0, 36],
    [37, 23, 9, 49, 24, 38, 10, 50],
    [39, 25, 11, 51, 26, 58, 12, 40],
    [52, 0, 0, 59, 27, 0, 13, 0],
    [60, 61, 0, 53, 0, 41, 28, 14],
];

fn key_mux_loc(key_idx: usize) -> (usize, &'static str, usize) {
    let target = (key_idx + 1) as u8;
    for (ic, row) in MUX_MATRIX.iter().enumerate() {
        for (st, &k) in row.iter().enumerate() {
            if k == target {
                return (ic, MUX_PINS[ic], st);
            }
        }
    }
    (99, "?", 99)
}

fn key_name(idx: usize) -> &'static str {
    LAYOUT.get(idx).map(|k| k.label).unwrap_or("?")
}

fn dump_config(dev: &LibhmkDevice) -> Result<()> {
    let st = dev.read_status()?;
    println!("=== DEVICE & CONFIG SNAPSHOT (READ-ONLY) ===");
    println!(
        "Product: {} | FW: 0x{:04X} | Profile: P{} | 8kHz: {} | XInput: {}",
        dev.product,
        st.version,
        st.profile + 1,
        st.options.high_polling_rate_enabled,
        st.options.xinput_enabled
    );
    if let Some(rgb) = st.rgb {
        println!(
            "RGB: preset={} brightness={}/255 unlock={} tachyon={} base_mode={} colorA=#{:02X}{:02X}{:02X} colorB=#{:02X}{:02X}{:02X}",
            rgb.preset_id,
            rgb.brightness,
            rgb.brightness_unlock,
            rgb.tachyon_mode,
            rgb.base_mode,
            rgb.base_color_a.r,
            rgb.base_color_a.g,
            rgb.base_color_a.b,
            rgb.base_color_b.r,
            rgb.base_color_b.g,
            rgb.base_color_b.b
        );
        for (i, l) in st.layers.iter().enumerate() {
            if l.fx_type != 0 {
                println!(
                    "  Layer {i}: fx={} blend={} dir={} speed={} width={} opacity={}",
                    l.fx_type, l.blend, l.dir, l.speed, l.width, l.opacity
                );
            }
        }
    }

    // Actuation summary
    println!("Key actuation (W, S, L-Shift, L-Win, A, D, Space):");
    for &idx in &[16usize, 30, 41, 54, 29, 31, 56] {
        let a = st.actuation[idx];
        println!(
            "  [{idx:02}] {:<11} act={:.2}mm ({}) rt_down={:.2}mm ({}) rt_up={:.2}mm ({}) cont={}",
            key_name(idx),
            dist_to_mm(a.actuation_point),
            a.actuation_point,
            dist_to_mm(a.rt_down),
            a.rt_down,
            dist_to_mm(a.rt_up),
            a.rt_up,
            a.continuous
        );
    }

    let mut adv_count = 0;
    for (slot, ak) in st.advanced_keys.iter().enumerate() {
        if ak.kind_id() != 0 {
            adv_count += 1;
            println!("  AdvKey[{slot}]: layer={} key={} ({}) kind={} data={:?}",
                ak.layer, ak.key, key_name(ak.key as usize), ak.kind_name(), ak.data);
        }
    }
    if adv_count == 0 {
        println!("Active Advanced Keys: none");
    }
    Ok(())
}

fn run_rest(dev: &LibhmkDevice, sweeps: usize) -> Result<()> {
    dump_config(dev)?;
    println!("\n=== REST STABILITY CAPTURE ({sweeps} sweeps, hands off) ===");

    let mut adcs: Vec<Vec<u16>> = (0..NUM_KEYS).map(|_| Vec::with_capacity(sweeps)).collect();
    let mut dists: Vec<Vec<u8>> = (0..NUM_KEYS).map(|_| Vec::with_capacity(sweeps)).collect();
    let t0 = Instant::now();
    for _ in 0..sweeps {
        let snap = dev.analog_info()?;
        for i in 0..NUM_KEYS {
            let (a, d) = snap[i];
            adcs[i].push(a);
            dists[i].push(d);
        }
    }
    let dt = t0.elapsed().as_secs_f64();
    println!("Captured {sweeps} sweeps in {:.3} s ({:.1} sweeps/s)", dt, sweeps as f64 / dt);

    struct KeyStat {
        idx: usize,
        min_a: u16,
        max_a: u16,
        mean_a: f64,
        sd_a: f64,
        min_d: u8,
        max_d: u8,
        nonzero_d_pct: f64,
    }

    let mut stats = Vec::with_capacity(NUM_KEYS);
    for i in 0..NUM_KEYS {
        let min_a = *adcs[i].iter().min().unwrap();
        let max_a = *adcs[i].iter().max().unwrap();
        let mean_a = adcs[i].iter().map(|&v| v as f64).sum::<f64>() / sweeps as f64;
        let var = adcs[i].iter().map(|&v| (v as f64 - mean_a).powi(2)).sum::<f64>() / sweeps as f64;
        let min_d = *dists[i].iter().min().unwrap();
        let max_d = *dists[i].iter().max().unwrap();
        let nz = dists[i].iter().filter(|&&d| d > 0).count();
        stats.push(KeyStat {
            idx: i,
            min_a,
            max_a,
            mean_a,
            sd_a: var.sqrt(),
            min_d,
            max_d,
            nonzero_d_pct: 100.0 * nz as f64 / sweeps as f64,
        });
    }

    println!("\nTop 20 keys by ADC stddev OR non-zero rest distance:");
    println!(
        "{:<4} {:<11} | {:>4} {:>4} {:>4} {:>5} | {:>4} {:>4} {:>6} {:>6} | {:>2} {:<3} {:>3}",
        "Idx", "Key", "Min", "Max", "Sprd", "SD", "Dmin", "Dmax", "MaxMM", "NZ%", "IC", "Pin", "Mux"
    );
    let mut ranked: Vec<&KeyStat> = stats.iter().collect();
    ranked.sort_by(|a, b| {
        b.max_d
            .cmp(&a.max_d)
            .then_with(|| b.sd_a.total_cmp(&a.sd_a))
    });
    for s in ranked.iter().take(20) {
        let (ic, pin, mux) = key_mux_loc(s.idx);
        println!(
            "[{:02}] {:<11} | {:>4} {:>4} {:>4} {:>5.2} | {:>4} {:>4} {:>5.2}m {:>5.1}% | {:>2} {:<3} {:>3}",
            s.idx,
            key_name(s.idx),
            s.min_a,
            s.max_a,
            s.max_a - s.min_a,
            s.sd_a,
            s.min_d,
            s.max_d,
            dist_to_mm(s.max_d),
            s.nonzero_d_pct,
            ic,
            pin,
            mux
        );
    }

    let nonzero_keys = stats.iter().filter(|s| s.max_d > 0).count();
    let mean_sd = stats.iter().map(|s| s.sd_a).sum::<f64>() / NUM_KEYS as f64;
    let max_sd = stats.iter().map(|s| s.sd_a).fold(0.0f64, f64::max);
    let max_spread = stats.iter().map(|s| s.max_a - s.min_a).max().unwrap_or(0);
    println!(
        "\nSummary: {nonzero_keys}/61 keys showed dist>0 at rest | mean_sd={mean_sd:.3} cnt | max_sd={max_sd:.3} cnt | max_spread={max_spread} cnt"
    );

    // Top 20 strongest pairwise correlations across ALL 61 keys
    let mut all_corrs: Vec<(usize, usize, f64)> = Vec::new();
    for i in 0..NUM_KEYS {
        if stats[i].sd_a < 0.2 { continue; }
        for j in (i + 1)..NUM_KEYS {
            if stats[j].sd_a < 0.2 { continue; }
            let cov: f64 = (0..sweeps)
                .map(|t| (adcs[i][t] as f64 - stats[i].mean_a) * (adcs[j][t] as f64 - stats[j].mean_a))
                .sum::<f64>()
                / sweeps as f64;
            let r = cov / (stats[i].sd_a * stats[j].sd_a);
            if r.abs() >= 0.25 {
                all_corrs.push((i, j, r));
            }
        }
    }
    all_corrs.sort_by(|a, b| b.2.abs().total_cmp(&a.2.abs()));
    println!("\nTop 20 strongest pairwise correlations across ALL keys (|r| >= 0.25):");
    for (i, j, r) in all_corrs.into_iter().take(20) {
        let (ici, pini, muxi) = key_mux_loc(i);
        let (icj, pinj, muxj) = key_mux_loc(j);
        println!(
            "  r={:+.3} | [{i:02}] {:<10} (IC{ici} {pini} m{muxi}) <-> [{j:02}] {:<10} (IC{icj} {pinj} m{muxj})",
            r, key_name(i), key_name(j)
        );
    }

    // Histograms for W, Left Shift, R, G, 5, \
    println!("\nADC value histograms for top noisy keys:");
    for &idx in &[16usize, 41, 18, 33, 5, 27, 48] {
        let mut counts = std::collections::BTreeMap::<u16, usize>::new();
        for &v in &adcs[idx] {
            *counts.entry(v).or_insert(0) += 1;
        }
        let hist: Vec<String> = counts.iter().map(|(v, c)| format!("{v}:{c}")).collect();
        let (ic, pin, mux) = key_mux_loc(idx);
        println!("  [{idx:02}] {:<11} (IC{ic} {pin} m{mux}): {}", key_name(idx), hist.join(" "));
    }

    // Check W vs every key
    let w_idx = 16usize;
    let w_mean = stats[w_idx].mean_a;
    let w_sd = stats[w_idx].sd_a;
    if w_sd > 0.01 {
        let mut corrs: Vec<(usize, f64)> = Vec::new();
        for i in 0..NUM_KEYS {
            if i == w_idx || stats[i].sd_a < 0.01 {
                continue;
            }
            let cov: f64 = (0..sweeps)
                .map(|t| (adcs[w_idx][t] as f64 - w_mean) * (adcs[i][t] as f64 - stats[i].mean_a))
                .sum::<f64>()
                / sweeps as f64;
            let r = cov / (w_sd * stats[i].sd_a);
            corrs.push((i, r));
        }
        corrs.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
        println!("\nTop 10 keys correlated with W [16] (PC5, mux=4) at rest:");
        for (i, r) in corrs.into_iter().take(10) {
            let (ic, pin, mux) = key_mux_loc(i);
            println!("  [{i:02}] {:<11} r={:+.3}  (IC={ic} {pin} mux={mux})", key_name(i), r);
        }
    }

    // Group mean stddev by Mux IC and by Mux State
    println!("\nMean ADC stddev by Mux IC (ADC rank):");
    for (ic, &pin) in MUX_PINS.iter().enumerate() {
        let vals: Vec<f64> = stats
            .iter()
            .filter(|s| key_mux_loc(s.idx).0 == ic)
            .map(|s| s.sd_a)
            .collect();
        let avg = vals.iter().sum::<f64>() / vals.len().max(1) as f64;
        let mx = vals.iter().copied().fold(0.0f64, f64::max);
        println!("  IC {ic} ({pin:<3}): mean_sd={avg:.3}  max_sd={mx:.3}");
    }
    println!("Mean ADC stddev by Mux State (PB5:PB3):");
    for mux in 0..8 {
        let vals: Vec<f64> = stats
            .iter()
            .filter(|s| key_mux_loc(s.idx).2 == mux)
            .map(|s| s.sd_a)
            .collect();
        let avg = vals.iter().sum::<f64>() / vals.len().max(1) as f64;
        let mx = vals.iter().copied().fold(0.0f64, f64::max);
        println!("  Mux {mux} ({mux:03b}): mean_sd={avg:.3}  max_sd={mx:.3}", );
    }

    // Also inspect W's time-series pattern (first 60 samples)
    println!("\nW [16] first 60 samples (adc:dist):");
    for chunk in adcs[w_idx].iter().zip(dists[w_idx].iter()).take(60).collect::<Vec<_>>().chunks(10) {
        let line: Vec<String> = chunk.iter().map(|&(a, d)| format!("{a}:{d}")).collect();
        println!("  {}", line.join("  "));
    }

    Ok(())
}

fn run_crosstalk(dev: &LibhmkDevice, secs: u64) -> Result<()> {
    println!("Baseline capture (100 sweeps, hands off)...");
    let mut base = vec![0.0f64; NUM_KEYS];
    for _ in 0..100 {
        let snap = dev.analog_info()?;
        for i in 0..NUM_KEYS {
            base[i] += snap[i].0 as f64;
        }
    }
    for b in &mut base {
        *b /= 100.0;
    }
    println!("Baseline ready. Monitoring for {secs}s — press ONE key at a time (e.g. W, S, L-Shift, A, D)...");
    let start = Instant::now();
    let mut last_print = Instant::now() - Duration::from_secs(1);
    while start.elapsed() < Duration::from_secs(secs) {
        let snap = dev.analog_info()?;
        let mut deltas: Vec<(usize, i32, u16, u8)> = snap
            .iter()
            .enumerate()
            .map(|(i, &(a, d))| (i, a as i32 - base[i].round() as i32, a, d))
            .filter(|&(_, delta, _, d)| delta.abs() >= 6 || d > 0)
            .collect();
        if !deltas.is_empty() && last_print.elapsed() >= Duration::from_millis(80) {
            deltas.sort_by_key(|a| std::cmp::Reverse(a.1.abs()));
            let items: Vec<String> = deltas
                .iter()
                .take(8)
                .map(|&(i, delta, a, d)| {
                    let (_ic, pin, mux) = key_mux_loc(i);
                    format!("{}({pin} m{mux}):{:+}cnt/{:.2}mm(raw={a})", key_name(i), delta, dist_to_mm(d))
                })
                .collect();
            println!("[{:5.2}s] {}", start.elapsed().as_secs_f64(), items.join(" | "));
            last_print = Instant::now();
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = env::args().collect();
    let dev = LibhmkDevice::open()?;
    match args.get(1).map(|s| s.as_str()).unwrap_or("rest") {
        "rest" => {
            let sweeps = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(500);
            run_rest(&dev, sweeps)
        }
        "crosstalk" => {
            let secs = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(10);
            run_crosstalk(&dev, secs)
        }
        other => anyhow::bail!("unknown mode {other:?} (use 'rest' or 'crosstalk')"),
    }
}
