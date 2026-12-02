//! Safe DuckBread IAP USB flasher for the MADLIONS MAD60 HE V2 Ultra
//! (Artery AT32F405RCT7, bootloader VID 373B PID 210D, usagePage 0x00FF / usage 0x01).
//!
//! Safety invariants enforced in code:
//! - Hard-locked base address `0x08010000` (never touches `0x08000000..0x08007FFF` bootloader).
//! - Hard-locked max payload `176 KB` (`0x2C000`, never touches `0x0803C000` EEPROM).
//! - Verifies `IapFileInfo` header (373B:1122 / 373B:210D), checksum, and Cortex-M4 vector table
//!   before opening any bootloader endpoint.
//! - `scan`, `inspect`, and `dry-run` are 100% read-only (zero writes, zero reboots).
//! - `flash` requires explicit `--i-confirm-flash` AND expects the keyboard to already be in
//!   `373B:210D` IAP mode.

use anyhow::{Context, Result, anyhow, bail};
use hidapi::{HidApi, HidDevice};
use std::{env, fs, path::Path, thread, time::Duration};

#[cfg(windows)]
mod win_guard {
    #[repr(C)]
    struct SystemPowerStatus {
        ac_line_status: u8,
        battery_flag: u8,
        battery_life_percent: u8,
        system_status_flag: u8,
        battery_life_time: u32,
        battery_full_life_time: u32,
    }

    const ES_CONTINUOUS: u32 = 0x8000_0000;
    const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;
    const ES_AWAYMODE_REQUIRED: u32 = 0x0000_0040;

    unsafe extern "system" {
        fn SetThreadExecutionState(es_flags: u32) -> u32;
        fn GetSystemPowerStatus(lp_system_power_status: *mut SystemPowerStatus) -> i32;
    }

    /// Prevents Windows sleep / idle suspend for the duration of a flash.
    pub struct SleepInhibitor;

    impl SleepInhibitor {
        pub fn acquire() -> Self {
            unsafe {
                SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_AWAYMODE_REQUIRED);
            }
            Self
        }
    }

    impl Drop for SleepInhibitor {
        fn drop(&mut self) {
            unsafe {
                SetThreadExecutionState(ES_CONTINUOUS);
            }
        }
    }

    /// Checks AC / battery status before flashing so a dying laptop battery
    /// cannot cut power mid-write.
    pub fn check_power_safety() -> anyhow::Result<String> {
        let mut st = SystemPowerStatus {
            ac_line_status: 255,
            battery_flag: 255,
            battery_life_percent: 255,
            system_status_flag: 0,
            battery_life_time: 0,
            battery_full_life_time: 0,
        };
        let ok = unsafe { GetSystemPowerStatus(&mut st) };
        if ok == 0 {
            return Ok("Power status unavailable (proceeding with caution)".into());
        }
        let ac = st.ac_line_status == 1;
        let no_battery = (st.battery_flag & 128) != 0;
        let pct = st.battery_life_percent;
        if !ac && !no_battery && pct <= 20 {
            anyhow::bail!(
                "REFUSED TO FLASH: laptop is on battery at {pct}% (<= 20%). Plug in AC power first!"
            );
        }
        if no_battery {
            Ok("Desktop AC power detected".into())
        } else if ac {
            Ok(format!("AC power connected (battery {pct}%)"))
        } else {
            Ok(format!("Battery power at {pct}% (consider plugging in AC before flashing)"))
        }
    }
}

#[cfg(not(windows))]
mod win_guard {
    pub struct SleepInhibitor;
    impl SleepInhibitor {
        pub fn acquire() -> Self { Self }
    }
    pub fn check_power_safety() -> anyhow::Result<String> {
        Ok("Non-Windows host".into())
    }
}

const NORMAL_VID: u16 = 0x373B;
const NORMAL_PID: u16 = 0x1122;
const LIBHMK_PID: u16 = 0x1123;
const BOOT_VID: u16 = 0x373B;
const BOOT_PID: u16 = 0x210D;
const DFU_VID: u16 = 0x2E3C;
const DFU_PID: u16 = 0xDF11;

const IAP_USAGE_PAGE: u16 = 0x00FF;
const IAP_USAGE: u16 = 0x0001;
const CFG_USAGE_PAGE: u16 = 0xFF60;
const CFG_USAGE: u16 = 0x0061;
const LIBHMK_USAGE_PAGE: u16 = 0xFFAB;
const LIBHMK_USAGE: u16 = 0x00AB;

const APP_BASE: u32 = 0x0801_0000;
const APP_MAX_LEN: usize = 176 * 1024;
const PAGE_SIZE: usize = 0x800; // 2 KB (AT32F405xC)
const CHUNK_SIZE: usize = 0x36; // 54 bytes per AA 03 packet
const CHECKSUM_SEED: u32 = 0x5555_5555;

struct ParsedIap {
    ver_major: u8,
    ver_minor: u8,
    payload: Vec<u8>,
    checksum: u32,
    msp: u32,
    reset: u32,
    hardfault: u32,
}

fn parse_and_verify(path: &Path) -> Result<ParsedIap> {
    let raw = fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    if raw.len() < 18 {
        bail!("file too small ({} bytes < 18)", raw.len());
    }
    let n_vid = u16::from_be_bytes([raw[0], raw[1]]);
    let n_pid = u16::from_be_bytes([raw[2], raw[3]]);
    let b_vid = u16::from_be_bytes([raw[4], raw[5]]);
    let b_pid = u16::from_be_bytes([raw[6], raw[7]]);
    let ver_major = raw[8];
    let ver_minor = raw[9];
    let fw_len = u32::from_be_bytes([raw[10], raw[11], raw[12], raw[13]]) as usize;

    if raw.len() != fw_len + 18 {
        bail!("length mismatch: file={} B, header expects {}", raw.len(), fw_len + 18);
    }
    if (n_vid, n_pid) != (NORMAL_VID, NORMAL_PID) {
        bail!("wrong normal VID:PID {:04X}:{:04X} (expected 373B:1122)", n_vid, n_pid);
    }
    if (b_vid, b_pid) != (BOOT_VID, BOOT_PID) {
        bail!("wrong boot VID:PID {:04X}:{:04X} (expected 373B:210D)", b_vid, b_pid);
    }
    if !(0x100..=APP_MAX_LEN).contains(&fw_len) {
        bail!("payload size {fw_len} outside safe bounds [256..{APP_MAX_LEN}]");
    }

    let payload = raw[14..14 + fw_len].to_vec();
    let stored_cksum = u32::from_be_bytes([
        raw[raw.len() - 4],
        raw[raw.len() - 3],
        raw[raw.len() - 2],
        raw[raw.len() - 1],
    ]);
    let sum: u32 = payload.iter().fold(0u32, |acc, &b| acc.wrapping_add(b as u32));
    let expected_cksum = CHECKSUM_SEED.wrapping_sub(sum);
    if stored_cksum != expected_cksum {
        bail!("checksum mismatch: stored 0x{stored_cksum:08X} != expected 0x{expected_cksum:08X}");
    }

    let msp = u32::from_le_bytes(payload[0..4].try_into().unwrap());
    let reset = u32::from_le_bytes(payload[4..8].try_into().unwrap());
    let hardfault = u32::from_le_bytes(payload[12..16].try_into().unwrap());
    let app_end = APP_BASE + fw_len as u32;

    if !(0x2000_0400..=0x2001_8000).contains(&msp) || (msp & 7) != 0 {
        bail!("invalid initial MSP 0x{msp:08X} (must be 8-byte aligned inside 96 KB SRAM)");
    }
    for (name, vec) in [("Reset_Handler", reset), ("HardFault_Handler", hardfault)] {
        if (vec & 1) == 0 || !(APP_BASE..app_end).contains(&(vec & !1)) {
            bail!("invalid {name} vector 0x{vec:08X} for app base 0x{APP_BASE:08X}");
        }
    }

    Ok(ParsedIap { ver_major, ver_minor, payload, checksum: stored_cksum, msp, reset, hardfault })
}

fn or_check(pkt: &[u8; 64]) -> u8 {
    pkt[..63].iter().fold(0u8, |acc, &b| acc | b)
}

fn send_iap_packet(dev: &HidDevice, pkt: &mut [u8; 64], timeout_ms: i32) -> Result<[u8; 64]> {
    pkt[63] = or_check(pkt);
    let mut out = [0u8; 65];
    out[0] = 0x00; // Report ID 0
    out[1..65].copy_from_slice(pkt);
    dev.write(&out).context("HID write to 373B:210D failed")?;

    let mut inp = [0u8; 65];
    for _ in 0..8 {
        let n = dev.read_timeout(&mut inp, timeout_ms).context("HID read from 373B:210D failed")?;
        if n == 0 {
            bail!("timeout waiting for 0xAA IAP reply");
        }
        let slice = if n == 65 && inp[0] == 0x00 { &inp[1..65] } else { &inp[..64.min(n)] };
        if !slice.is_empty() && slice[0] == 0xAA {
            let mut reply = [0u8; 64];
            reply[..slice.len()].copy_from_slice(slice);
            return Ok(reply);
        }
    }
    bail!("did not receive 0xAA reply from 373B:210D")
}

fn scan_usb() -> Result<()> {
    let api = HidApi::new().context("init hidapi")?;
    let mut found = false;
    for d in api.device_list() {
        let (v, p) = (d.vendor_id(), d.product_id());
        if (v, p) == (NORMAL_VID, NORMAL_PID)
            || (v, p) == (NORMAL_VID, LIBHMK_PID)
            || (v, p) == (BOOT_VID, BOOT_PID)
            || (v, p) == (DFU_VID, DFU_PID)
        {
            found = true;
            let role = match (v, p) {
                (NORMAL_VID, NORMAL_PID) => "STOCK APP (MAD60 HE V2)",
                (NORMAL_VID, LIBHMK_PID) => "CUSTOM LIBHMK APP (MAD60 HE V2)",
                (BOOT_VID, BOOT_PID) => "DUCKBREAD IAP BOOTLOADER",
                (DFU_VID, DFU_PID) => "ARTERY ROM USB DFU",
                _ => "OTHER",
            };
            println!(
                "  [{role}] VID:PID={v:04X}:{p:04X} usagePage=0x{:04X} usage=0x{:04X} prod={:?}",
                d.usage_page(),
                d.usage(),
                d.product_string().unwrap_or("")
            );
        }
    }
    if !found {
        println!("  No MAD60 HE V2 / libhmk / DuckBread IAP / Artery DFU HID interfaces found.");
    }
    Ok(())
}

fn ping_libhmk() -> Result<()> {
    let api = HidApi::new()?;
    let info = api
        .device_list()
        .find(|d| {
            d.vendor_id() == NORMAL_VID
                && d.product_id() == LIBHMK_PID
                && d.usage_page() == LIBHMK_USAGE_PAGE
                && d.usage() == LIBHMK_USAGE
        })
        .ok_or_else(|| anyhow!("libhmk Raw HID interface (373B:1123 FFAB/AB) not found"))?;
    let dev = info.open_device(&api)?;
    let mut out = [0u8; 65];
    out[0] = 0x00; // Report ID 0
    out[1] = 0x00; // COMMAND_FIRMWARE_VERSION
    dev.write(&out).context("sending COMMAND_FIRMWARE_VERSION")?;
    let mut inp = [0u8; 65];
    let n = dev.read_timeout(&mut inp, 2000).context("reading reply")?;
    if n < 3 {
        bail!("short/empty reply ({n} bytes)");
    }
    let slice = if n == 65 && inp[0] == 0x00 { &inp[1..65] } else { &inp[..n] };
    let ver = u16::from_le_bytes([slice[1], slice[2]]);
    println!("libhmk ALIVE! cmd_echo=0x{:02X} firmware_version=0x{:04X}", slice[0], ver);
    Ok(())
}

fn analog_info_libhmk() -> Result<()> {
    let api = HidApi::new()?;
    let info = api
        .device_list()
        .find(|d| {
            d.vendor_id() == NORMAL_VID
                && d.product_id() == LIBHMK_PID
                && d.usage_page() == LIBHMK_USAGE_PAGE
                && d.usage() == LIBHMK_USAGE
        })
        .ok_or_else(|| anyhow!("libhmk Raw HID interface (373B:1123 FFAB/AB) not found"))?;
    let dev = info.open_device(&api)?;
    let mut keys: Vec<(u16, u8)> = Vec::with_capacity(61);
    for offset in [0u8, 21, 42] {
        let mut out = [0u8; 65];
        out[0] = 0x00; // Report ID 0
        out[1] = 0x05; // COMMAND_ANALOG_INFO
        out[2] = offset;
        dev.write(&out).context("sending COMMAND_ANALOG_INFO")?;
        let mut inp = [0u8; 65];
        let n = dev.read_timeout(&mut inp, 2000).context("reading analog info")?;
        let slice = if n == 65 && inp[0] == 0x00 { &inp[1..65] } else { &inp[..n] };
        if slice.is_empty() || slice[0] != 0x05 {
            bail!("unexpected COMMAND_ANALOG_INFO reply: {:?}", &slice[..slice.len().min(8)]);
        }
        let count = (61 - offset as usize).min(21);
        for i in 0..count {
            let base = 1 + i * 3;
            let adc = u16::from_le_bytes([slice[base], slice[base + 1]]);
            let dist = slice[base + 2];
            keys.push((adc, dist));
        }
    }
    let min_adc = keys.iter().map(|k| k.0).min().unwrap_or(0);
    let max_adc = keys.iter().map(|k| k.0).max().unwrap_or(0);
    let max_dist = keys.iter().map(|k| k.1).max().unwrap_or(0);
    println!("libhmk live Hall sensors (61 keys): adc_range=[{min_adc}..{max_adc}] max_dist={max_dist}/255");
    for (idx, (adc, dist)) in keys.iter().enumerate() {
        print!("  [{idx:02}]={adc:4}({dist:3})");
        if (idx + 1) % 7 == 0 || idx + 1 == keys.len() {
            println!();
        }
    }
    Ok(())
}

fn open_libhmk_raw_hid() -> Result<HidDevice> {
    let api = HidApi::new()?;
    let info = api
        .device_list()
        .find(|d| {
            d.vendor_id() == NORMAL_VID
                && d.product_id() == LIBHMK_PID
                && d.usage_page() == LIBHMK_USAGE_PAGE
                && d.usage() == LIBHMK_USAGE
        })
        .ok_or_else(|| anyhow!("libhmk Raw HID interface (373B:1123 FFAB/AB) not found"))?;
    info.open_device(&api).context("opening libhmk Raw HID")
}

fn libhmk_xfer(dev: &HidDevice, payload: &[u8]) -> Result<[u8; 64]> {
    let mut out = [0u8; 65];
    out[0] = 0x00;
    let n = payload.len().min(64);
    out[1..1 + n].copy_from_slice(&payload[..n]);
    dev.write(&out).context("writing libhmk Raw HID")?;
    let mut inp = [0u8; 65];
    let r = dev.read_timeout(&mut inp, 2000).context("reading libhmk Raw HID")?;
    if r == 0 {
        bail!("timeout waiting for libhmk Raw HID reply");
    }
    let slice = if r == 65 && inp[0] == 0x00 { &inp[1..65] } else { &inp[..64.min(r)] };
    let mut reply = [0u8; 64];
    reply[..slice.len()].copy_from_slice(slice);
    Ok(reply)
}

fn rgb_status_libhmk() -> Result<()> {
    let dev = open_libhmk_raw_hid()?;
    let rep = libhmk_xfer(&dev, &[0xE0])?;
    if rep[0] != 0xE0 {
        bail!("RGB extension not supported (reply cmd=0x{:02X})", rep[0]);
    }
    let brightness = rep[1];
    let unlock = rep[2] != 0;
    let tachyon = rep[3] != 0;
    let preset = rep[4];
    let base_mode = rep[5];
    let base_dir = rep[6];
    let (ra, ga, ba) = (rep[7], rep[8], rep[9]);
    let (rb, gb, bb) = (rep[10], rep[11], rep[12]);
    println!(
        "RGB State: preset={preset} brightness={brightness}/255 ({}%) unlock={unlock} tachyon={tachyon}",
        (brightness as u32 * 100) / 255
    );
    println!(
        "  Base: mode={base_mode} dir={base_dir} colorA=#{ra:02X}{ga:02X}{ba:02X} colorB=#{rb:02X}{gb:02X}{bb:02X}"
    );
    for idx in 0u8..4 {
        let lr = libhmk_xfer(&dev, &[0xE2, idx])?;
        if lr[0] == 0xE2 && lr[1] != 0 {
            println!(
                "  Layer {idx}: fx={} blend={} dir={} speed={} width={} opacity={} A=#{:02X}{:02X}{:02X} B=#{:02X}{:02X}{:02X}",
                lr[1], lr[2], lr[3], lr[4], lr[5], lr[6], lr[7], lr[8], lr[9], lr[10], lr[11], lr[12]
            );
        }
    }
    Ok(())
}

fn rgb_preset_libhmk(preset: u8) -> Result<()> {
    let dev = open_libhmk_raw_hid()?;
    let rep = libhmk_xfer(&dev, &[0xE6, preset])?;
    if rep[0] != 0xE6 {
        bail!("failed to apply preset {preset} (reply 0x{:02X})", rep[0]);
    }
    println!("Applied RGB preset {preset}!");
    rgb_status_libhmk()
}

fn rgb_tachyon_libhmk(enable: bool) -> Result<()> {
    let dev = open_libhmk_raw_hid()?;
    let mut rep = libhmk_xfer(&dev, &[0xE0])?;
    if rep[0] != 0xE0 {
        bail!("RGB extension not supported (reply 0x{:02X})", rep[0]);
    }
    rep[0] = 0xE1; // COMMAND_RGB_SET_STATE
    rep[3] = if enable { 1 } else { 0 };
    let ack = libhmk_xfer(&dev, &rep[..13])?;
    if ack[0] != 0xE1 {
        bail!("failed to set tachyon={enable} (reply 0x{:02X})", ack[0]);
    }
    println!("Tachyon Mode set to {}!", if enable { "ON" } else { "OFF" });
    rgb_status_libhmk()
}

fn send_boot_jump(cmd_byte3: u8, label: &str) -> Result<()> {
    let api = HidApi::new()?;
    // 1. Check if custom libhmk (373B:1123 FFAB/AB) is connected (for IAP jump 0x98)
    if cmd_byte3 == 0x98
        && let Some(info) = api.device_list().find(|d| {
            d.vendor_id() == NORMAL_VID
                && d.product_id() == LIBHMK_PID
                && d.usage_page() == LIBHMK_USAGE_PAGE
                && d.usage() == LIBHMK_USAGE
        })
    {
        let dev = info.open_device(&api)?;
        let mut out = [0u8; 65];
        out[0] = 0x00; // Report ID 0
        out[1] = 0x02; // COMMAND_BOOTLOADER
        println!("Found libhmk (373B:1123 FFAB/AB). Sending COMMAND_BOOTLOADER (0x02) -> {label}...");
        dev.write(&out).context("sending libhmk COMMAND_BOOTLOADER")?;
        println!("Sent. Wait ~2 seconds for 373B:210D USB re-enumeration.");
        return Ok(());
    }
    // 2. Otherwise check stock HE 1.01 (373B:1122 FF60/61)
    let info = api
        .device_list()
        .find(|d| {
            d.vendor_id() == NORMAL_VID
                && d.product_id() == NORMAL_PID
                && d.usage_page() == CFG_USAGE_PAGE
                && d.usage() == CFG_USAGE
        })
        .ok_or_else(|| anyhow!("Neither libhmk (373B:1123 FFAB/AB) nor stock MAD60 HE V2 (373B:1122 FF60/61) found"))?;
    let dev = info.open_device(&api)?;
    let mut out = [0u8; 33];
    out[0] = 0x00;
    out[1] = 0x96;
    out[2] = 0x96;
    out[3] = 0x96;
    out[4] = cmd_byte3;
    println!("Found stock HE 1.01 (373B:1122 FF60/61). Sending 96 96 96 {cmd_byte3:02X} ({label})...");
    dev.write(&out).context("sending jump packet")?;
    println!("Sent. Wait ~2 seconds for USB re-enumeration.");
    Ok(())
}

fn do_flash(iap: &ParsedIap) -> Result<()> {
    let power_msg = win_guard::check_power_safety()?;
    println!("Power check: {power_msg}");
    let _no_sleep = win_guard::SleepInhibitor::acquire();

    let api = HidApi::new()?;
    let info = api
        .device_list()
        .find(|d| {
            d.vendor_id() == BOOT_VID
                && d.product_id() == BOOT_PID
                && d.usage_page() == IAP_USAGE_PAGE
                && d.usage() == IAP_USAGE
        })
        .ok_or_else(|| anyhow!("DuckBread IAP bootloader (373B:210D usagePage=0x00FF usage=0x01) not found"))?;

    let dev = info.open_device(&api).context("opening 373B:210D IAP interface")?;
    let page_count = iap.payload.len().div_ceil(PAGE_SIZE) as u32;
    println!(
        "Opened 373B:210D (Windows sleep inhibited). Do NOT unplug USB-C during the ~2-4s write window!"
    );
    println!(
        "Flashing {} bytes ({page_count} x 2 KB pages) to 0x{APP_BASE:08X} (bootloader 0x08000000 UNTOUCHED)...",
        iap.payload.len()
    );
    thread::sleep(Duration::from_millis(2000));

    // 1. AA 01: Init
    let mut pkt = [0u8; 64];
    pkt[0] = 0xAA;
    pkt[1] = 0x01;
    pkt[2..6].copy_from_slice(&page_count.to_be_bytes());
    pkt[6..10].copy_from_slice(&APP_BASE.to_be_bytes());
    let _ = send_iap_packet(&dev, &mut pkt, 3000).context("AA 01 Init")?;
    println!("  [1/4] AA 01 Init OK");

    // 2. AA 02: Erase
    pkt.fill(0);
    pkt[0] = 0xAA;
    pkt[1] = 0x02;
    pkt[2..6].copy_from_slice(&page_count.to_be_bytes());
    pkt[6..10].copy_from_slice(&APP_BASE.to_be_bytes());
    let _ = send_iap_packet(&dev, &mut pkt, 5000).context("AA 02 Erase")?;
    let erase_wait_ms = (page_count as u64) * 20;
    println!("  [2/4] AA 02 Erase ACK (waiting {erase_wait_ms} ms)...");
    thread::sleep(Duration::from_millis(erase_wait_ms));

    // 3. AA 03: Write pages in 54-byte chunks
    let mut total_pkts = 0usize;
    for page_idx in 0..(page_count as usize) {
        let page_start = page_idx * PAGE_SIZE;
        let page_end = (page_start + PAGE_SIZE).min(iap.payload.len());
        let page_slice = &iap.payload[page_start..page_end];
        let chunks = page_slice.len().div_ceil(CHUNK_SIZE);

        for chunk_idx in 0..chunks {
            let off_in_page = chunk_idx * CHUNK_SIZE;
            let chunk = &page_slice[off_in_page..(off_in_page + CHUNK_SIZE).min(page_slice.len())];
            let abs_addr = APP_BASE + (page_start + off_in_page) as u32;
            let is_last = if chunk_idx + 1 == chunks { 1u8 } else { 0u8 };

            pkt.fill(0);
            pkt[0] = 0xAA;
            pkt[1] = 0x03;
            pkt[2..6].copy_from_slice(&abs_addr.to_be_bytes());
            pkt[6] = chunk_idx as u8;
            pkt[7] = chunk.len() as u8;
            pkt[8] = is_last;
            pkt[9..9 + chunk.len()].copy_from_slice(chunk);

            let reply = send_iap_packet(&dev, &mut pkt, 3000)
                .with_context(|| format!("AA 03 write failed at page {page_idx} chunk {chunk_idx} (0x{abs_addr:08X})"))?;
            if reply[63] != pkt[63] {
                bail!(
                    "Write ACK check-byte mismatch at 0x{abs_addr:08X}: sent 0x{:02X}, recv 0x{:02X}",
                    pkt[63],
                    reply[63]
                );
            }
            total_pkts += 1;
        }
        if (page_idx + 1) % 8 == 0 || page_idx + 1 == page_count as usize {
            println!("  [3/4] Wrote page {}/{page_count} ({total_pkts} packets)...", page_idx + 1);
        }
    }

    // 4. AA 96: Reboot into app
    pkt.fill(0);
    pkt[0] = 0xAA;
    pkt[1] = 0x96;
    pkt[63] = or_check(&pkt);
    let mut out = [0u8; 65];
    out[0] = 0x00; // Report ID 0
    out[1..65].copy_from_slice(&pkt);
    dev.write(&out).context("HID write for AA 96 Reboot failed")?;
    // DuckBread IAP may reset the MCU immediately before returning an IN packet,
    // causing USB disconnect during read — treat disconnect/timeout as non-fatal.
    let mut inp = [0u8; 65];
    match dev.read_timeout(&mut inp, 1500) {
        Ok(n) if n > 0 => println!("  [4/4] AA 96 Reboot ACK received ({n} B). Flash complete!"),
        Ok(_) => println!("  [4/4] AA 96 Reboot sent (device rebooted before reply). Flash complete!"),
        Err(e) => println!("  [4/4] AA 96 Reboot sent (USB detached as expected: {e}). Flash complete!"),
    }
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("Usage:");
        eprintln!("  mad60_iap_flash scan");
        eprintln!("  mad60_iap_flash ping-libhmk");
        eprintln!("  mad60_iap_flash analog-info");
        eprintln!("  mad60_iap_flash rgb-status");
        eprintln!("  mad60_iap_flash rgb-preset <0..7>");
        eprintln!("  mad60_iap_flash tachyon <on|off>");
        eprintln!("  mad60_iap_flash dry-run <file.bin>");
        eprintln!("  mad60_iap_flash enter-iap --i-backed-up-settings");
        eprintln!("  mad60_iap_flash enter-dfu --i-backed-up-settings");
        eprintln!("  mad60_iap_flash flash <file.bin> --i-confirm-flash");
        return Ok(());
    }

    match args[1].as_str() {
        "scan" => scan_usb(),
        "ping-libhmk" => ping_libhmk(),
        "analog-info" => analog_info_libhmk(),
        "rgb-status" => rgb_status_libhmk(),
        "rgb-preset" => {
            let p: u8 = args
                .get(2)
                .ok_or_else(|| anyhow!("missing preset id 0..7"))?
                .parse()?;
            rgb_preset_libhmk(p)
        }
        "tachyon" => {
            let mode = args.get(2).map(|s| s.as_str()).unwrap_or("");
            match mode {
                "on" | "1" | "true" => rgb_tachyon_libhmk(true),
                "off" | "0" | "false" => rgb_tachyon_libhmk(false),
                _ => bail!("usage: mad60_iap_flash tachyon <on|off>"),
            }
        }
        "dry-run" => {
            let p = Path::new(args.get(2).ok_or_else(|| anyhow!("missing <file.bin>"))?);
            let iap = parse_and_verify(p)?;
            let power_msg = win_guard::check_power_safety()?;
            println!("DRY-RUN VERIFICATION PASS: {}", p.display());
            println!("  power:   {power_msg}");
            println!("  version: {:X}.{:02X} | payload: {} B ({} x 2 KB pages) | checksum: 0x{:08X}",
                iap.ver_major, iap.ver_minor, iap.payload.len(), iap.payload.len().div_ceil(PAGE_SIZE), iap.checksum);
            println!("  target:  0x{APP_BASE:08X}..0x{:08X} (bootloader 0x08000000..0x08007FFF UNTOUCHED)",
                APP_BASE + iap.payload.len() as u32);
            println!("  vectors: MSP=0x{:08X} Reset=0x{:08X} HardFault=0x{:08X}", iap.msp, iap.reset, iap.hardfault);
            println!("Connected USB interfaces (read-only scan):");
            scan_usb()
        }
        "enter-iap" => {
            if args.get(2).map(|s| s.as_str()) != Some("--i-backed-up-settings") {
                bail!("refused: pass --i-backed-up-settings (entering IAP wipes EEPROM + EasyFlash)");
            }
            send_boot_jump(0x98, "DuckBread IAP 373B:210D")
        }
        "enter-dfu" => {
            if args.get(2).map(|s| s.as_str()) != Some("--i-backed-up-settings") {
                bail!("refused: pass --i-backed-up-settings (entering ROM DFU wipes EEPROM + EasyFlash)");
            }
            send_boot_jump(0x96, "Artery ROM USB DFU 2E3C:DF11")
        }
        "flash" => {
            let p = Path::new(args.get(2).ok_or_else(|| anyhow!("missing <file.bin>"))?);
            if args.get(3).map(|s| s.as_str()) != Some("--i-confirm-flash") {
                bail!("refused: pass --i-confirm-flash to write flash over 373B:210D");
            }
            let iap = parse_and_verify(p)?;
            do_flash(&iap)
        }
        other => bail!("unknown subcommand {other:?}"),
    }
}
