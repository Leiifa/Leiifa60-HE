//! Safe DuckBread IAP USB flasher, offline firmware verifier, and Windows
//! power/sleep guards for the MADLIONS MAD60 HE V2 Ultra (`AT32F405RCT7`).
//!
//! Safety invariants enforced in code:
//! - Hard-locked load base `0x08010000` (factory 32 KB DuckBread IAP bootloader
//!   at `0x08000000..0x08007FFF` is NEVER erased or written).
//! - Hard-locked max payload: `176 KB` for stock images, `120 KB` for custom
//!   `libhmk` builds (strictly below `WL_BASE_ADDRESS = 0x0802E000`).
//! - Verifies `IapFileInfo` header (`373B:1122` / `373B:210D`), exact checksum
//!   `(0x55555555 - sum) & 0xFFFFFFFF`, Cortex-M4 vector table (96 KB SRAM MSP,
//!   Thumb bit), and for custom builds verifies Page-0 `MD60` self-CRC32 plus
//!   non-looping Page-0 NMI/Fault handlers.

use anyhow::{Context, Result, anyhow, bail};
use hidapi::{HidApi, HidDevice};
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

pub const NORMAL_VID: u16 = 0x373B;
pub const NORMAL_PID: u16 = 0x1122;
pub const LIBHMK_PID: u16 = 0x1123;
pub const BOOT_VID: u16 = 0x373B;
pub const BOOT_PID: u16 = 0x210D;
pub const DFU_VID: u16 = 0x2E3C;
pub const DFU_PID: u16 = 0xDF11;

pub const IAP_USAGE_PAGE: u16 = 0x00FF;
pub const IAP_USAGE: u16 = 0x0001;
pub const CFG_USAGE_PAGE: u16 = 0xFF60;
pub const CFG_USAGE: u16 = 0x0061;
pub const LIBHMK_USAGE_PAGE: u16 = 0xFFAB;
pub const LIBHMK_USAGE: u16 = 0x00AB;

pub const APP_BASE: u32 = 0x0801_0000;
pub const APP_MAX_LEN_STOCK: usize = 176 * 1024;
pub const APP_MAX_LEN_CUSTOM: usize = 120 * 1024;
pub const PAGE_SIZE: usize = 0x800; // 2 KB AT32F405xC flash page
pub const CHUNK_SIZE: usize = 0x36; // 54 bytes per AA 03 packet
pub const CHECKSUM_SEED: u32 = 0x5555_5555;
pub const SRAM_MIN_MSP: u32 = 0x2000_0400;
pub const SRAM_END_96K: u32 = 0x2001_8000;
pub const SRAM_CUSTOM_TOP: u32 = 0x2001_7FF0;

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
            return Ok("Power status unavailable".into());
        }
        let ac = st.ac_line_status == 1;
        let no_battery = (st.battery_flag & 128) != 0;
        let pct = st.battery_life_percent;
        if !ac && !no_battery && pct <= 20 {
            anyhow::bail!(
                "Battery is at {pct}% (<= 20%) without AC power. Plug in AC power before flashing."
            );
        }
        if no_battery {
            Ok("Desktop AC power detected".into())
        } else if ac {
            Ok(format!("AC power connected (battery {pct}%)"))
        } else {
            Ok(format!("Battery power at {pct}% (AC recommended)"))
        }
    }
}

#[cfg(not(windows))]
mod win_guard {
    pub struct SleepInhibitor;
    impl SleepInhibitor {
        pub fn acquire() -> Self {
            Self
        }
    }
    pub fn check_power_safety() -> anyhow::Result<String> {
        Ok("Non-Windows host".into())
    }
}

pub use win_guard::{SleepInhibitor, check_power_safety};

/// Which USB mode the MAD60 HE V2 is currently enumerating in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UsbMode {
    Disconnected,
    StockHe101,
    CustomLibhmk,
    DuckBreadIap,
    ArteryDfu,
}

impl UsbMode {
    pub fn label(self) -> &'static str {
        match self {
            UsbMode::Disconnected => "Not connected",
            UsbMode::StockHe101 => "Stock HE 1.01 (373B:1122)",
            UsbMode::CustomLibhmk => "Custom libhmk 8 kHz (373B:1123)",
            UsbMode::DuckBreadIap => "DuckBread IAP Bootloader (373B:210D)",
            UsbMode::ArteryDfu => "Artery ROM USB DFU (2E3C:DF11)",
        }
    }
}

/// Which firmware image slot in the Safe 3-Way Firmware Switcher.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FirmwareSlot {
    StockHe101,
    CustomLibhmk,
}

impl FirmwareSlot {
    pub fn title(self) -> &'static str {
        match self {
            FirmwareSlot::StockHe101 => "Factory Stock (HE 1.01)",
            FirmwareSlot::CustomLibhmk => "Custom libhmk (8 kHz + Layered RGB)",
        }
    }

    pub fn is_custom(self) -> bool {
        matches!(self, FirmwareSlot::CustomLibhmk)
    }

    /// Per-user storage path inside `%APPDATA%\Leiifa60-HE\firmware\` so imported
    /// firmware images travel with the app config rather than being bundled in the repo.
    pub fn app_storage_path(self) -> Option<PathBuf> {
        let base = std::env::var_os("APPDATA").map(PathBuf::from)?;
        let file = match self {
            FirmwareSlot::StockHe101 => "stock.bin",
            FirmwareSlot::CustomLibhmk => "custom.bin",
        };
        Some(base.join("Leiifa60-HE").join("firmware").join(file))
    }

    /// Verify a user-selected `.bin` offline for this slot and copy it into the app's
    /// local firmware storage (`%APPDATA%\Leiifa60-HE\firmware\`).
    pub fn import_verified(self, src: &Path) -> Result<(PathBuf, ParsedIap)> {
        let parsed = parse_and_verify_file(src, self.is_custom())?;
        let dst = self
            .app_storage_path()
            .ok_or_else(|| anyhow!("Could not locate %APPDATA% folder to store firmware"))?;
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
        }
        fs::copy(src, &dst).with_context(|| format!("copy {} to {}", src.display(), dst.display()))?;
        Ok((dst, parsed))
    }

    /// Default relative path inside the repository workspace.
    pub fn default_rel_path(self) -> &'static str {
        match self {
            FirmwareSlot::StockHe101 => "research/firmware/stock/MAD60HE_V2_Ultra_V101_stock.bin",
            FirmwareSlot::CustomLibhmk => "firmware/builds/mad60he-v2-stage4-rgb-iap.bin",
        }
    }

    /// Locate the firmware file: checks user-imported `%APPDATA%\Leiifa60-HE\firmware\`
    /// first, then falls back to workspace/exe-relative paths.
    pub fn locate(self) -> Option<PathBuf> {
        if let Some(app_p) = self.app_storage_path()
            && app_p.is_file()
        {
            return Some(app_p);
        }
        let rel = Path::new(self.default_rel_path());
        if rel.is_file() {
            return Some(rel.to_path_buf());
        }
        if let Ok(exe) = std::env::current_exe() {
            for anc in exe.ancestors().take(4) {
                let p = anc.join(rel);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
        None
    }
}

/// Persistent per-user path for the user's saved default Stock HE 1.01 configuration.
pub fn app_default_stock_backup_path() -> PathBuf {
    if let Some(base) = std::env::var_os("APPDATA").map(PathBuf::from) {
        return base.join("Leiifa60-HE").join("backups").join("stock-default.json");
    }
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("backups").join("stock-default.json")))
        .unwrap_or_else(|| PathBuf::from("backups").join("stock-default.json"))
}

/// Verified `IapFileInfo` firmware image ready to flash to `0x08010000`.
#[derive(Clone, Debug)]
pub struct ParsedIap {
    pub path: PathBuf,
    pub ver_major: u8,
    pub ver_minor: u8,
    pub payload: Vec<u8>,
    pub checksum: u32,
    pub msp: u32,
    pub reset: u32,
    pub hardfault: u32,
    pub is_custom: bool,
    pub page0_crc32: Option<u32>,
}

impl ParsedIap {
    pub fn page_count(&self) -> u32 {
        self.payload.len().div_ceil(PAGE_SIZE) as u32
    }

    pub fn version_string(&self) -> String {
        format!("{:X}.{:02X}", self.ver_major, self.ver_minor)
    }
}

/// Scan an already-populated `HidApi` device list to detect current keyboard mode.
fn detect_usb_mode_in(api: &HidApi) -> UsbMode {
    let mut mode = UsbMode::Disconnected;
    for d in api.device_list() {
        match (d.vendor_id(), d.product_id()) {
            (BOOT_VID, BOOT_PID) => return UsbMode::DuckBreadIap,
            (NORMAL_VID, LIBHMK_PID) => mode = UsbMode::CustomLibhmk,
            (NORMAL_VID, NORMAL_PID) if mode == UsbMode::Disconnected => mode = UsbMode::StockHe101,
            (DFU_VID, DFU_PID) if mode == UsbMode::Disconnected => mode = UsbMode::ArteryDfu,
            _ => {}
        }
    }
    mode
}

/// Refresh an existing `HidApi` handle and detect current keyboard mode without
/// re-initializing hidapi from scratch.
pub fn detect_usb_mode_with(api: &mut HidApi) -> UsbMode {
    if api.refresh_devices().is_err() {
        return UsbMode::Disconnected;
    }
    detect_usb_mode_in(api)
}

/// Read-only USB HID scan to detect current keyboard mode.
pub fn detect_usb_mode() -> UsbMode {
    let Ok(api) = HidApi::new() else {
        return UsbMode::Disconnected;
    };
    detect_usb_mode_in(&api)
}

/// Standard IEEE 802.3 CRC32 (matches `mad60_verify_app_crc` and `zlib.crc32`).
pub fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320u32 & mask);
        }
    }
    !crc
}

/// Parse and verify an `IapFileInfo` `.bin` container in memory.
pub fn parse_and_verify_bytes(raw: &[u8], path: PathBuf, is_custom: bool) -> Result<ParsedIap> {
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

    let expected_len = fw_len.checked_add(18).ok_or_else(|| anyhow!("payload length overflow ({fw_len})"))?;
    if raw.len() != expected_len {
        bail!("length mismatch: file={} B, header expects {}", raw.len(), expected_len);
    }
    if (n_vid, n_pid) != (NORMAL_VID, NORMAL_PID) {
        bail!("wrong normal VID:PID {:04X}:{:04X} (expected 373B:1122)", n_vid, n_pid);
    }
    if (b_vid, b_pid) != (BOOT_VID, BOOT_PID) {
        bail!("wrong boot VID:PID {:04X}:{:04X} (expected 373B:210D)", b_vid, b_pid);
    }
    let max_len = if is_custom { APP_MAX_LEN_CUSTOM } else { APP_MAX_LEN_STOCK };
    if !(0x200..=max_len).contains(&fw_len) {
        bail!("payload size {fw_len} outside safe bounds [512..{max_len}]");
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
    let nmi = u32::from_le_bytes(payload[8..12].try_into().unwrap());
    let hardfault = u32::from_le_bytes(payload[12..16].try_into().unwrap());
    let memmanage = u32::from_le_bytes(payload[16..20].try_into().unwrap());
    let busfault = u32::from_le_bytes(payload[20..24].try_into().unwrap());
    let usagefault = u32::from_le_bytes(payload[24..28].try_into().unwrap());
    let app_end = APP_BASE + fw_len as u32;
    let max_msp = if is_custom { SRAM_CUSTOM_TOP } else { SRAM_END_96K };

    if !(SRAM_MIN_MSP..=max_msp).contains(&msp) || (msp & 7) != 0 {
        bail!("invalid initial MSP 0x{msp:08X} (must be 8-byte aligned inside [0x{SRAM_MIN_MSP:08X}..0x{max_msp:08X}])");
    }
    for (name, vec) in [
        ("Reset_Handler", reset),
        ("NMI_Handler", nmi),
        ("HardFault_Handler", hardfault),
        ("MemManage_Handler", memmanage),
        ("BusFault_Handler", busfault),
        ("UsageFault_Handler", usagefault),
    ] {
        if (vec & 1) == 0 || !(APP_BASE..app_end).contains(&(vec & !1)) {
            bail!("invalid {name} vector 0x{vec:08X} for app base 0x{APP_BASE:08X}");
        }
    }

    let mut page0_crc32 = None;
    if is_custom {
        // Every startup + fault handler must reside in Page 0 and NOT be `b .` (0xE7FE)
        for (name, vec, check_loop) in [
            ("Reset_Handler", reset, false),
            ("NMI_Handler", nmi, true),
            ("HardFault_Handler", hardfault, true),
            ("MemManage_Handler", memmanage, true),
            ("BusFault_Handler", busfault, true),
            ("UsageFault_Handler", usagefault, true),
        ] {
            let addr = vec & !1;
            if addr >= APP_BASE + PAGE_SIZE as u32 {
                bail!("{name} at 0x{addr:08X} is outside Page 0");
            }
            if check_loop {
                let off = (addr - APP_BASE) as usize;
                if off + 1 >= payload.len() {
                    bail!("{name} at 0x{addr:08X} extends past payload end");
                }
                let hw = u16::from_le_bytes([payload[off], payload[off + 1]]);
                if hw == 0xE7FE {
                    bail!("{name} starts with infinite loop `b .` (0xE7FE)");
                }
            }
        }

        // Verify Page-0 MD60 power-outage self-CRC32 header
        let p0_end = PAGE_SIZE.min(payload.len());
        let hdr_off = payload[..p0_end]
            .windows(4)
            .position(|w| w == b"MD60")
            .ok_or_else(|| anyhow!("missing Page-0 MD60 self-CRC32 header"))?;
        if hdr_off + 16 > p0_end {
            bail!("MD60 header crosses Page 0 boundary");
        }
        let hdr_len = u32::from_le_bytes(payload[hdr_off + 4..hdr_off + 8].try_into().unwrap()) as usize;
        let hdr_crc = u32::from_le_bytes(payload[hdr_off + 8..hdr_off + 12].try_into().unwrap());
        if hdr_len != payload.len() {
            bail!("MD60 header app_len={hdr_len} != payload length {}", payload.len());
        }
        let mut tmp = payload.clone();
        tmp[hdr_off + 4..hdr_off + 12].fill(0);
        let calc = crc32_ieee(&tmp);
        if calc != hdr_crc {
            bail!("MD60 Page-0 self-CRC32 mismatch: header 0x{hdr_crc:08X} != calc 0x{calc:08X}");
        }
        page0_crc32 = Some(hdr_crc);
    }

    Ok(ParsedIap {
        path,
        ver_major,
        ver_minor,
        payload,
        checksum: stored_cksum,
        msp,
        reset,
        hardfault,
        is_custom,
        page0_crc32,
    })
}

/// Read and verify an `IapFileInfo` `.bin` file on disk.
pub fn parse_and_verify_file(path: &Path, is_custom: bool) -> Result<ParsedIap> {
    let raw = fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    parse_and_verify_bytes(&raw, path.to_path_buf(), is_custom)
}

fn or_check(pkt: &[u8; 64]) -> u8 {
    pkt[..63].iter().fold(0u8, |acc, &b| acc | b)
}

fn send_iap_packet(dev: &HidDevice, pkt: &mut [u8; 64], timeout_ms: i32) -> Result<[u8; 64]> {
    pkt[63] = or_check(pkt);
    let mut out = [0u8; 65];
    out[0] = 0x00;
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

/// Command the currently connected keyboard (either Custom `libhmk` `373B:1123`
/// or Stock HE 1.01 `373B:1122`) to jump cleanly into DuckBread IAP (`373B:210D`).
/// If already in `373B:210D`, returns `Ok(())` immediately.
pub fn enter_duckbread_iap() -> Result<()> {
    let api = HidApi::new().context("init hidapi")?;
    if api.device_list().any(|d| d.vendor_id() == BOOT_VID && d.product_id() == BOOT_PID) {
        return Ok(());
    }
    if let Some(info) = api.device_list().find(|d| {
        d.vendor_id() == NORMAL_VID
            && d.product_id() == LIBHMK_PID
            && d.usage_page() == LIBHMK_USAGE_PAGE
            && d.usage() == LIBHMK_USAGE
    }) {
        let dev = info.open_device(&api).context("opening libhmk Raw HID")?;
        let mut out = [0u8; 65];
        out[0] = 0x00;
        out[1] = 0x02; // COMMAND_BOOTLOADER
        dev.write(&out).context("sending libhmk COMMAND_BOOTLOADER")?;
        return Ok(());
    }
    if let Some(info) = api.device_list().find(|d| {
        d.vendor_id() == NORMAL_VID
            && d.product_id() == NORMAL_PID
            && d.usage_page() == CFG_USAGE_PAGE
            && d.usage() == CFG_USAGE
    }) {
        let dev = info.open_device(&api).context("opening stock HE 1.01 config HID")?;
        let mut out = [0u8; 33];
        out[0] = 0x00;
        out[1] = 0x96;
        out[2] = 0x96;
        out[3] = 0x96;
        out[4] = 0x98; // DuckBread IAP jump
        dev.write(&out).context("sending stock IAP jump 96 96 96 98")?;
        return Ok(());
    }
    bail!("No MAD60 HE V2 (stock 373B:1122, custom 373B:1123, or bootloader 373B:210D) found")
}

/// Wait up to `timeout` for the DuckBread IAP (`373B:210D`, `0x00FF/0x0001`) interface to enumerate.
pub fn wait_for_iap(timeout: Duration) -> Result<()> {
    let start = std::time::Instant::now();
    while start.elapsed() < timeout {
        if let Ok(api) = HidApi::new()
            && api.device_list().any(|d| {
                d.vendor_id() == BOOT_VID
                    && d.product_id() == BOOT_PID
                    && d.usage_page() == IAP_USAGE_PAGE
                    && d.usage() == IAP_USAGE
            })
        {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(200));
    }
    bail!("Timed out waiting for DuckBread IAP bootloader (373B:210D 0x00FF/0x0001)")
}

/// Flash a verified [`ParsedIap`] image over `373B:210D`, reporting human-readable
/// progress messages via `on_progress`.
pub fn flash_iap_with_progress(
    iap: &ParsedIap,
    mut on_progress: impl FnMut(&str),
) -> Result<()> {
    let power_msg = check_power_safety()?;
    on_progress(&format!("Power check OK: {power_msg}"));
    let _no_sleep = SleepInhibitor::acquire();

    let api = HidApi::new()?;
    let info = api
        .device_list()
        .find(|d| {
            d.vendor_id() == BOOT_VID
                && d.product_id() == BOOT_PID
                && d.usage_page() == IAP_USAGE_PAGE
                && d.usage() == IAP_USAGE
        })
        .ok_or_else(|| anyhow!("DuckBread IAP bootloader (373B:210D) not found"))?;

    let dev = info.open_device(&api).context("opening 373B:210D IAP interface")?;
    // Drain any stale queued HID reports before starting the IAP handshake.
    let mut junk = [0u8; 65];
    for _ in 0..32 {
        match dev.read_timeout(&mut junk, 5) {
            Ok(n) if n > 0 => {}
            _ => break,
        }
    }
    let page_count = iap.page_count();
    on_progress(&format!(
        "Opened bootloader · flashing {} B ({page_count} pages) to 0x{APP_BASE:08X}…",
        iap.payload.len()
    ));
    thread::sleep(Duration::from_millis(1200));

    // 1. AA 01: Init
    let mut pkt = [0u8; 64];
    pkt[0] = 0xAA;
    pkt[1] = 0x01;
    pkt[2..6].copy_from_slice(&page_count.to_be_bytes());
    pkt[6..10].copy_from_slice(&APP_BASE.to_be_bytes());
    let init_reply = send_iap_packet(&dev, &mut pkt, 3000).context("AA 01 Init")?;
    if init_reply[0] != 0xAA || init_reply[1] != 0x01 {
        bail!("AA 01 Init unexpected reply {:02X} {:02X}", init_reply[0], init_reply[1]);
    }

    // 2. AA 02: Erase
    pkt.fill(0);
    pkt[0] = 0xAA;
    pkt[1] = 0x02;
    pkt[2..6].copy_from_slice(&page_count.to_be_bytes());
    pkt[6..10].copy_from_slice(&APP_BASE.to_be_bytes());
    let erase_reply = send_iap_packet(&dev, &mut pkt, 5000).context("AA 02 Erase")?;
    if erase_reply[0] != 0xAA || erase_reply[1] != 0x02 {
        bail!("AA 02 Erase unexpected reply {:02X} {:02X}", erase_reply[0], erase_reply[1]);
    }
    let erase_wait_ms = (page_count as u64) * 20;
    on_progress(&format!("Erasing {page_count} app pages (bootloader untouched)…"));
    thread::sleep(Duration::from_millis(erase_wait_ms));

    // 3. AA 03: Write pages in 54-byte chunks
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

            let reply = send_iap_packet(&dev, &mut pkt, 3000).with_context(|| {
                format!("AA 03 write failed at page {page_idx} chunk {chunk_idx} (0x{abs_addr:08X})")
            })?;
            if reply[1] != 0x03 || reply[63] != pkt[63] {
                bail!(
                    "Write ACK mismatch at 0x{abs_addr:08X}: sent cmd 0x03 or=0x{:02X}, recv cmd 0x{:02X} or=0x{:02X}",
                    pkt[63],
                    reply[1],
                    reply[63]
                );
            }
        }
        if (page_idx + 1) % 4 == 0 || page_idx + 1 == page_count as usize {
            on_progress(&format!("Writing page {}/{page_count}…", page_idx + 1));
        }
    }

    // 4. AA 96: Reboot into app (treat USB disconnect during reply read as success)
    pkt.fill(0);
    pkt[0] = 0xAA;
    pkt[1] = 0x96;
    pkt[63] = or_check(&pkt);
    let mut out = [0u8; 65];
    out[0] = 0x00;
    out[1..65].copy_from_slice(&pkt);
    dev.write(&out).context("HID write for AA 96 Reboot failed")?;
    let mut inp = [0u8; 65];
    let _ = dev.read_timeout(&mut inp, 1500);
    on_progress("Rebooting keyboard into new firmware…");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_synthetic_custom(corrupt_crc: bool, bad_hardfault: bool) -> Vec<u8> {
        let mut payload = vec![0u8; 4096];
        // Vector table: MSP=0x20017FF0, Reset=0x08010201, NMI..UsageFault in Page 0
        payload[0..4].copy_from_slice(&0x2001_7FF0u32.to_le_bytes());
        payload[4..8].copy_from_slice(&0x0801_0201u32.to_le_bytes());
        for i in 2..7 {
            let addr = APP_BASE + 0x220 + (i as u32) * 4 + 1;
            payload[i * 4..i * 4 + 4].copy_from_slice(&addr.to_le_bytes());
        }
        if bad_hardfault {
            let off = 0x220 + 3 * 4;
            payload[off..off + 2].copy_from_slice(&0xE7FEu16.to_le_bytes());
        }
        // MD60 header at offset 0x1E0
        payload[0x1E0..0x1E4].copy_from_slice(b"MD60");
        let crc = crc32_ieee(&payload);
        let stored_crc = if corrupt_crc { crc ^ 1 } else { crc };
        let plen = payload.len() as u32;
        payload[0x1E4..0x1E8].copy_from_slice(&plen.to_le_bytes());
        payload[0x1E8..0x1EC].copy_from_slice(&stored_crc.to_le_bytes());

        let mut container = Vec::with_capacity(payload.len() + 18);
        container.extend_from_slice(&NORMAL_VID.to_be_bytes());
        container.extend_from_slice(&NORMAL_PID.to_be_bytes());
        container.extend_from_slice(&BOOT_VID.to_be_bytes());
        container.extend_from_slice(&BOOT_PID.to_be_bytes());
        container.push(2);
        container.push(2);
        container.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        container.extend_from_slice(&payload);
        let sum = payload.iter().fold(0u32, |a, &b| a.wrapping_add(b as u32));
        container.extend_from_slice(&CHECKSUM_SEED.wrapping_sub(sum).to_be_bytes());
        container
    }

    #[test]
    fn valid_synthetic_custom_passes() {
        let raw = make_synthetic_custom(false, false);
        let parsed = parse_and_verify_bytes(&raw, PathBuf::from("test.bin"), true).unwrap();
        assert_eq!(parsed.page_count(), 2);
        assert!(parsed.page0_crc32.is_some());
    }

    #[test]
    fn rejects_corrupt_page0_crc() {
        let raw = make_synthetic_custom(true, false);
        let err = parse_and_verify_bytes(&raw, PathBuf::from("test.bin"), true).unwrap_err();
        assert!(format!("{err:#}").contains("MD60 Page-0 self-CRC32 mismatch"));
    }

    #[test]
    fn rejects_infinite_loop_hardfault() {
        let raw = make_synthetic_custom(false, true);
        let err = parse_and_verify_bytes(&raw, PathBuf::from("test.bin"), true).unwrap_err();
        assert!(format!("{err:#}").contains("infinite loop"));
    }

    #[test]
    fn rejects_odd_length_boundary_vector_without_panicking() {
        let mut payload = vec![0x00u8; 0x201]; // odd length >= 0x200
        let msp: u32 = 0x2001_7F00;
        payload[0..4].copy_from_slice(&msp.to_le_bytes());
        // Reset_Handler inside payload; HardFault points to the final single byte (off = 0x200)
        payload[4..8].copy_from_slice(&(APP_BASE + 0x41).to_le_bytes());
        for i in 0..5 {
            let v = if i == 1 { APP_BASE + 0x201 } else { APP_BASE + 0x51 };
            payload[8 + i * 4..12 + i * 4].copy_from_slice(&v.to_le_bytes());
        }
        let mut container = Vec::with_capacity(payload.len() + 18);
        container.extend_from_slice(&NORMAL_VID.to_be_bytes());
        container.extend_from_slice(&NORMAL_PID.to_be_bytes());
        container.extend_from_slice(&BOOT_VID.to_be_bytes());
        container.extend_from_slice(&BOOT_PID.to_be_bytes());
        container.push(2);
        container.push(2);
        container.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        container.extend_from_slice(&payload);
        let sum = payload.iter().fold(0u32, |a, &b| a.wrapping_add(b as u32));
        container.extend_from_slice(&CHECKSUM_SEED.wrapping_sub(sum).to_be_bytes());
        let err = parse_and_verify_bytes(&container, PathBuf::from("odd.bin"), true).unwrap_err();
        assert!(format!("{err:#}").contains("extends past payload end"));
    }

    #[test]
    fn verifies_real_repo_firmware_images_if_present() {
        if let Some(p) = FirmwareSlot::StockHe101.locate() {
            let parsed = parse_and_verify_file(&p, false).expect("stock image valid");
            assert_eq!(parsed.page_count(), 39);
        }
        if let Some(p) = FirmwareSlot::CustomLibhmk.locate() {
            let parsed = parse_and_verify_file(&p, true).expect("custom Stage 4 image valid");
            assert!(parsed.page0_crc32.is_some());
        }
    }
}
