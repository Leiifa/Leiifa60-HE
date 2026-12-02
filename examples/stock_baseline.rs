//! Read-only Stock HE 1.01 baseline benchmark for Phase 6 -> Phase 7 comparison.
//!
//! Sends ONLY read requests (`info`, `light`, `mode`, `switch_types`, `02 96 1C`).
//! Never modifies any setting on the keyboard.

use anyhow::Result;
use madctl::{
    device::Keyboard,
    features::{keymap as km, lighting, performance as perf},
    proto,
};
use serde::Serialize;
use std::{fs, path::Path, time::Instant};

#[derive(Serialize)]
struct LatencyStats {
    samples: usize,
    min_us: f64,
    mean_us: f64,
    p50_us: f64,
    p95_us: f64,
    p99_us: f64,
    max_us: f64,
    stddev_us: f64,
}

#[derive(Serialize)]
struct KeyNoise {
    label: String,
    row: u8,
    col: u8,
    switch_type: u8,
    cal_rest_adc: u16,
    cal_bottom_adc: u16,
    cal_span_counts: i32,
    actuation_mm: f32,
    rt_on: bool,
    rt_press_mm: f32,
    rt_release_mm: f32,
    adc_min: u16,
    adc_max: u16,
    adc_spread: u16,
    adc_mean: f64,
    adc_stddev: f64,
    depth_max_mm: f32,
}

#[derive(Serialize)]
struct StockPipelineMeta {
    mcu: &'static str,
    sysclk_mhz: u32,
    usb_speed: &'static str,
    usb_binterval: u8,
    usb_polling_hz: u32,
    hall_adc_rate_hz: u32,
    hall_board_scan_hz: u32,
    adc_ringbuf_samples: u8,
    adc_trimmed_mean_bypass_delta: u16,
    adc_filter_group_delay_ms: f64,
    adc_deadband_released_counts: u8,
    adc_deadband_pressed_counts: u8,
    rt_min_floor_below_3mm: f32,
    competitive_mode_active_in_fw: bool,
}

#[derive(Serialize)]
struct BaselineReport {
    captured_at_utc: String,
    device_product: String,
    he_version: String,
    via_protocol: u16,
    uptime_ms: u32,
    backlight_effect: u8,
    backlight_brightness_raw: u8,
    backlight_brightness_pct: u8,
    backlight_color_hex: String,
    competitive_mode: bool,
    false_touch: bool,
    deadzone_top_mm: f32,
    deadzone_bottom_mm: f32,
    stock_pipeline: StockPipelineMeta,
    single_packet_rtt: LatencyStats,
    full_board_sweep_rtt: LatencyStats,
    full_board_sweeps_per_sec: f64,
    sweeps_captured: usize,
    board_noise_summary: BoardNoiseSummary,
    cal_span_summary: CalSpanSummary,
    keys: Vec<KeyNoise>,
}

#[derive(Serialize)]
struct CalSpanSummary {
    min_span_counts: i32,
    min_span_key: String,
    mean_span_counts: f64,
    max_span_counts: i32,
    max_span_key: String,
    avg_counts_per_mm_at_3p5mm: f64,
}

#[derive(Serialize)]
struct BoardNoiseSummary {
    key_count: usize,
    mean_spread_counts: f64,
    median_spread_counts: f64,
    max_spread_counts: u16,
    max_spread_key: String,
    mean_stddev_counts: f64,
    max_stddev_counts: f64,
    any_rest_depth_flicker: bool,
}

fn stats(mut vals: Vec<f64>) -> LatencyStats {
    vals.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = vals.len();
    let mean = vals.iter().sum::<f64>() / n as f64;
    let var = vals.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n as f64;
    let pct = |p: f64| vals[((n - 1) as f64 * p).round() as usize];
    LatencyStats {
        samples: n,
        min_us: vals[0],
        mean_us: mean,
        p50_us: pct(0.50),
        p95_us: pct(0.95),
        p99_us: pct(0.99),
        max_us: vals[n - 1],
        stddev_us: var.sqrt(),
    }
}

fn main() -> Result<()> {
    let mut kb = Keyboard::open()?;
    let he_ver = proto::he_version(&mut kb)?;
    let via = proto::via_protocol(&mut kb)?;
    let uptime = proto::uptime_ms(&mut kb)?;
    let light = lighting::get_light_info(&mut kb)?;
    let comp = perf::get_competitive_mode(&mut kb)?.on;
    let ft = perf::get_false_touch_prevention(&mut kb)?.on;
    let dz = proto::get_deadzone(&mut kb)?;
    let types = proto::get_switch_types(&mut kb)?;

    eprintln!(
        "Connected: {} (HE {}, VIA {}, uptime {} ms, light eff={} {}% #{:02X}{:02X}{:02X})",
        kb.product,
        he_ver,
        via,
        uptime,
        light.effect.id(),
        lighting::brightness_percent(light.brightness),
        light.color.r,
        light.color.g,
        light.color.b
    );

    // 1. Single-packet HID round-trip latency (500 back-to-back 02 96 1C reads of 4 keys)
    const RTT_N: usize = 500;
    let mut rtt_us = Vec::with_capacity(RTT_N);
    for _ in 0..RTT_N {
        let t0 = Instant::now();
        let _ = proto::custom(&mut kb, true, 0x1C, &[0, 0, 0, 0, 4])?;
        rtt_us.push(t0.elapsed().as_secs_f64() * 1e6);
    }
    let single_packet_rtt = stats(rtt_us);

    // 2. Full 61-key idle noise floor (300 complete board sweeps)
    const SWEEPS: usize = 300;
    let mut samples_adc: Vec<Vec<u16>> = (0..proto::KEYS).map(|_| Vec::with_capacity(SWEEPS)).collect();
    let mut depth_max: Vec<f32> = vec![0.0; proto::KEYS];
    let mut sweep_us = Vec::with_capacity(SWEEPS);
    let t_all = Instant::now();
    for _ in 0..SWEEPS {
        let t0 = Instant::now();
        let frame = proto::live(&mut kb)?;
        sweep_us.push(t0.elapsed().as_secs_f64() * 1e6);
        for (i, k) in frame.iter().enumerate() {
            samples_adc[i].push(k.adc);
            if k.depth > depth_max[i] {
                depth_max[i] = k.depth;
            }
        }
    }
    let total_sec = t_all.elapsed().as_secs_f64();
    let full_board_sweep_rtt = stats(sweep_us);

    // 3. Per-key calibrated rest/bottom ADC + actuation/RT dump (read-only GET 02 96 0C)
    let mut keys = Vec::with_capacity(km::LAYOUT.len());
    for k in km::LAYOUT {
        let i = proto::key_index(k.row as usize, k.col as usize);
        let r = proto::custom(&mut kb, true, 0x0C, &[k.row, k.col])?;
        let cal_rest_adc = proto::be16(&r, 5);
        let cal_bottom_adc = proto::be16(&r, 7);
        let actuation_mm = proto::raw_to_mm(proto::be16(&r, 9));
        let rt_on = r[11] != 0;
        let rt_release_mm = proto::raw_to_mm(proto::be16(&r, 12));
        let rt_press_mm = proto::raw_to_mm(proto::be16(&r, 14));

        let v = &samples_adc[i];
        let min = *v.iter().min().unwrap();
        let max = *v.iter().max().unwrap();
        let mean = v.iter().map(|&x| x as f64).sum::<f64>() / v.len() as f64;
        let var = v.iter().map(|&x| (x as f64 - mean).powi(2)).sum::<f64>() / v.len() as f64;
        keys.push(KeyNoise {
            label: k.label.to_string(),
            row: k.row,
            col: k.col,
            switch_type: types[i],
            cal_rest_adc,
            cal_bottom_adc,
            cal_span_counts: cal_rest_adc as i32 - cal_bottom_adc as i32,
            actuation_mm,
            rt_on,
            rt_press_mm,
            rt_release_mm,
            adc_min: min,
            adc_max: max,
            adc_spread: max - min,
            adc_mean: (mean * 100.0).round() / 100.0,
            adc_stddev: (var.sqrt() * 1000.0).round() / 1000.0,
            depth_max_mm: depth_max[i],
        });
    }

    let mut spreads: Vec<f64> = keys.iter().map(|k| k.adc_spread as f64).collect();
    spreads.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let worst = keys.iter().max_by_key(|k| k.adc_spread).unwrap();
    let max_sd = keys.iter().map(|k| k.adc_stddev).fold(0.0f64, f64::max);
    let mean_sd = keys.iter().map(|k| k.adc_stddev).sum::<f64>() / keys.len() as f64;
    let mean_sp = spreads.iter().sum::<f64>() / spreads.len() as f64;
    let med_sp = spreads[spreads.len() / 2];

    let min_span = keys.iter().min_by_key(|k| k.cal_span_counts).unwrap();
    let max_span = keys.iter().max_by_key(|k| k.cal_span_counts).unwrap();
    let mean_span =
        keys.iter().map(|k| k.cal_span_counts as f64).sum::<f64>() / keys.len() as f64;

    let report = BaselineReport {
        captured_at_utc: "2026-12-01".into(),
        device_product: kb.product.clone(),
        he_version: he_ver,
        via_protocol: via,
        uptime_ms: uptime,
        backlight_effect: light.effect.id(),
        backlight_brightness_raw: light.brightness,
        backlight_brightness_pct: lighting::brightness_percent(light.brightness),
        backlight_color_hex: format!("#{:02X}{:02X}{:02X}", light.color.r, light.color.g, light.color.b),
        competitive_mode: comp,
        false_touch: ft,
        deadzone_top_mm: dz.top,
        deadzone_bottom_mm: dz.bottom,
        stock_pipeline: StockPipelineMeta {
            mcu: "Artery AT32F405xC (Cortex-M4F, 256 KB Flash, 96 KB SRAM)",
            sysclk_mhz: 196,
            usb_speed: "USB 2.0 High-Speed (480 Mbps)",
            usb_binterval: 1,
            usb_polling_hz: 8000,
            hall_adc_rate_hz: 32000,
            hall_board_scan_hz: 4000,
            adc_ringbuf_samples: 9,
            adc_trimmed_mean_bypass_delta: 65,
            adc_filter_group_delay_ms: 1.0,
            adc_deadband_released_counts: 5,
            adc_deadband_pressed_counts: 8,
            rt_min_floor_below_3mm: 0.02,
            competitive_mode_active_in_fw: false,
        },
        single_packet_rtt,
        full_board_sweep_rtt,
        full_board_sweeps_per_sec: (SWEEPS as f64 / total_sec * 10.0).round() / 10.0,
        sweeps_captured: SWEEPS,
        board_noise_summary: BoardNoiseSummary {
            key_count: keys.len(),
            mean_spread_counts: (mean_sp * 100.0).round() / 100.0,
            median_spread_counts: med_sp,
            max_spread_counts: worst.adc_spread,
            max_spread_key: worst.label.clone(),
            mean_stddev_counts: (mean_sd * 1000.0).round() / 1000.0,
            max_stddev_counts: (max_sd * 1000.0).round() / 1000.0,
            any_rest_depth_flicker: keys.iter().any(|k| k.depth_max_mm > 0.0),
        },
        cal_span_summary: CalSpanSummary {
            min_span_counts: min_span.cal_span_counts,
            min_span_key: min_span.label.clone(),
            mean_span_counts: (mean_span * 10.0).round() / 10.0,
            max_span_counts: max_span.cal_span_counts,
            max_span_key: max_span.label.clone(),
            avg_counts_per_mm_at_3p5mm: ((mean_span / 3.5) * 10.0).round() / 10.0,
        },
        keys,
    };

    let out_dir = Path::new("research/benchmarks");
    fs::create_dir_all(out_dir)?;
    let out_path = out_dir.join("stock-he-1.01-baseline-2026-12-01.json");
    fs::write(&out_path, serde_json::to_string_pretty(&report)?)?;

    println!("Saved: {}", out_path.display());
    println!(
        "Single HID RTT (n={}): p50={:.0} us, mean={:.0} us, p95={:.0} us, p99={:.0} us, max={:.0} us (sd={:.0} us)",
        report.single_packet_rtt.samples,
        report.single_packet_rtt.p50_us,
        report.single_packet_rtt.mean_us,
        report.single_packet_rtt.p95_us,
        report.single_packet_rtt.p99_us,
        report.single_packet_rtt.max_us,
        report.single_packet_rtt.stddev_us
    );
    println!(
        "Full-board sweep (n={}): {:.1} sweeps/s | p50={:.0} us, p99={:.0} us, max={:.0} us",
        SWEEPS,
        report.full_board_sweeps_per_sec,
        report.full_board_sweep_rtt.p50_us,
        report.full_board_sweep_rtt.p99_us,
        report.full_board_sweep_rtt.max_us
    );
    println!(
        "Idle ADC noise (61 keys): mean spread={:.2} counts, median={:.0}, worst={} ({} counts), mean sd={:.3}, max sd={:.3}, rest depth flicker={}",
        report.board_noise_summary.mean_spread_counts,
        report.board_noise_summary.median_spread_counts,
        report.board_noise_summary.max_spread_key,
        report.board_noise_summary.max_spread_counts,
        report.board_noise_summary.mean_stddev_counts,
        report.board_noise_summary.max_stddev_counts,
        report.board_noise_summary.any_rest_depth_flicker
    );
    println!(
        "Calibrated ADC span (61 keys): min={} ({}), mean={:.1}, max={} ({}) | avg {:.1} counts/mm @ 3.5 mm",
        report.cal_span_summary.min_span_counts,
        report.cal_span_summary.min_span_key,
        report.cal_span_summary.mean_span_counts,
        report.cal_span_summary.max_span_counts,
        report.cal_span_summary.max_span_key,
        report.cal_span_summary.avg_counts_per_mm_at_3p5mm
    );
    Ok(())
}
