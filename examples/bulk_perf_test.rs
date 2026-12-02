//! Round-trip test for the bulk (buffer) actuation and rapid-trigger writes.
//!
//!   cargo run --release --example bulk_perf_test -- test
//!       Reads all 70 positions, changes Esc, K and Fn (first, middle and last
//!       packet of each buffer), writes all 70 back, reads again and checks
//!       that exactly those values changed and everything else, including the
//!       empty matrix slots, is unchanged.
//!   cargo run --release --example bulk_perf_test -- verify
//!       Only reads and prints the three test keys (after unplugging).
//!   cargo run --release --example bulk_perf_test -- restore <backup.json>
//!       Writes actuation, rapid trigger and deadzone from a backup with the
//!       bulk path and checks the read-back matches the backup exactly.

use anyhow::{bail, Result};
use madctl::backup::Backup;
use madctl::device::Keyboard;
use madctl::proto::{self, Rt, KEYS};

const TEST_KEYS: [(&str, usize); 3] = [("Esc (0,0)", 0), ("K (2,8)", 36), ("Fn (4,12)", 68)];

fn same(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.005
}
fn same_rt(a: &Rt, b: &Rt) -> bool {
    a.on == b.on && same(a.press, b.press) && same(a.release, b.release)
}

fn check(act: &[f32], rt: &[Rt], want_act: &[f32], want_rt: &[Rt]) -> usize {
    let mut bad = 0;
    for i in 0..KEYS {
        if !same(act[i], want_act[i]) {
            println!("  MISMATCH actuation[{i}]: read {:.2}, expected {:.2}", act[i], want_act[i]);
            bad += 1;
        }
        if !same_rt(&rt[i], &want_rt[i]) {
            println!(
                "  MISMATCH rt[{i}]: read {}/{:.2}/{:.2}, expected {}/{:.2}/{:.2}",
                rt[i].on, rt[i].press, rt[i].release, want_rt[i].on, want_rt[i].press, want_rt[i].release
            );
            bad += 1;
        }
    }
    bad
}

fn print_keys(act: &[f32], rt: &[Rt]) {
    for (name, i) in TEST_KEYS {
        println!(
            "  {name:10} actuation {:.2}  rt {} re-press {:.2} release {:.2}",
            act[i], if rt[i].on { "on" } else { "off" }, rt[i].press, rt[i].release
        );
    }
    let s = 2 * 14 + 12;
    println!("  slot (2,12) actuation {:.2}  rt re-press {:.2} release {:.2}", act[s], rt[s].press, rt[s].release);
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let mode = args.get(1).map(String::as_str).unwrap_or("");
    let mut kb = Keyboard::open()?;
    let he = proto::he_version(&mut kb)?;
    if he != "1.01" {
        bail!("firmware HE {he} is not the verified 1.01; refusing");
    }

    match mode {
        "verify" => {
            let act = proto::get_actuation_all(&mut kb)?;
            let rt = proto::get_rt_all(&mut kb)?;
            print_keys(&act, &rt);
        }
        "test" => {
            let act0 = proto::get_actuation_all(&mut kb)?;
            let rt0 = proto::get_rt_all(&mut kb)?;
            println!("Before:");
            print_keys(&act0, &rt0);
            let mut act = act0.clone();
            let mut rt = rt0.clone();
            for (k, (_, i)) in TEST_KEYS.iter().enumerate() {
                act[*i] = 1.70 + 0.10 * k as f32; // 1.70, 1.80, 1.90
                rt[*i] = Rt { on: true, press: 0.25 + 0.05 * k as f32, release: 0.35 + 0.05 * k as f32 };
            }
            proto::set_actuation_all(&mut kb, &act)?;
            proto::set_rt_all(&mut kb, &rt)?;
            let act1 = proto::get_actuation_all(&mut kb)?;
            let rt1 = proto::get_rt_all(&mut kb)?;
            println!("After bulk write:");
            print_keys(&act1, &rt1);
            let bad = check(&act1, &rt1, &act, &rt);
            println!("{} of {} positions checked, {bad} mismatches", KEYS, KEYS);
        }
        "restore" => {
            let path = args.get(2).ok_or_else(|| anyhow::anyhow!("restore needs a backup path"))?;
            let b: Backup = serde_json::from_str(&std::fs::read_to_string(path)?)?;
            proto::set_actuation_all(&mut kb, &b.actuation)?;
            proto::set_rt_all(&mut kb, &b.rt)?;
            proto::set_deadzone(&mut kb, &b.deadzone)?;
            let act = proto::get_actuation_all(&mut kb)?;
            let rt = proto::get_rt_all(&mut kb)?;
            let dz = proto::get_deadzone(&mut kb)?;
            let mut bad = check(&act, &rt, &b.actuation, &b.rt);
            if !same(dz.top, b.deadzone.top) || !same(dz.bottom, b.deadzone.bottom) {
                println!("  MISMATCH deadzone: read {:.2}/{:.2}", dz.top, dz.bottom);
                bad += 1;
            }
            print_keys(&act, &rt);
            println!("  deadzone top {:.2} bottom {:.2}", dz.top, dz.bottom);
            println!("Restored from {path}: {bad} mismatches");
        }
        _ => bail!("usage: bulk_perf_test test | verify | restore <backup.json>"),
    }
    Ok(())
}
