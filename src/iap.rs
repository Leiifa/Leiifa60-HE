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
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

/// Atomically write `bytes` to `path` via a unique sibling temp file + flush +
/// atomic replace (`MoveFileExW(MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)` on Windows).
pub fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    let pid = std::process::id();
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string());
    let tmp = path.with_file_name(format!(".{file_name}.{pid}.{seq}.tmp"));

    let write_res = (|| -> std::io::Result<()> {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }

    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        const MOVEFILE_REPLACE_EXISTING: u32 = 0x1;
        const MOVEFILE_WRITE_THROUGH: u32 = 0x8;
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn MoveFileExW(
                lp_existing_file_name: *const u16,
                lp_new_file_name: *const u16,
                dw_flags: u32,
            ) -> i32;
        }
        let src_w: Vec<u16> = tmp
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let dst_w: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let ok = unsafe {
            MoveFileExW(
                src_w.as_ptr(),
                dst_w.as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        };
        if ok == 0 {
            let err = std::io::Error::last_os_error();
            let _ = fs::remove_file(&tmp);
            return Err(err);
        }
        Ok(())
    }

    #[cfg(not(windows))]
    {
        if let Err(e) = fs::rename(&tmp, path) {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
        Ok(())
    }
}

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

/// Verified Custom `libhmk` v2.14 firmware embedded into the binary for portable flashing
/// (59,626 B, 30 pages, SHA-256 `5220d116c90d10d6b4b568dd53b6ae57248b55a9e6355b21e57a5c0fbb2624a8`).
pub const EMBEDDED_CUSTOM_IAP: &[u8] =
    include_bytes!("../firmware/builds/mad60he-v2-stage4-rgb-iap.bin");

pub const GITHUB_RELEASES_URL: &str = "https://github.com/Leiifa/Leiifa60-HE/releases/latest";
#[cfg(windows)]
const GITHUB_RELEASES_API_URL: &str =
    "https://api.github.com/repos/Leiifa/Leiifa60-HE/releases/latest";
#[cfg(windows)]
const MAX_HTTP_RESPONSE_BYTES: usize = 256 * 1024;
#[cfg(windows)]
const HTTP_TIMEOUT_MS: i32 = 8_000;
const ALLOWED_GITHUB_HOSTS: &[&str] = &[
    "api.github.com",
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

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

/// Where a resolved verified firmware image came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FirmwareSource {
    Embedded,
    AppStorage(PathBuf),
    Workspace(PathBuf),
}

impl FirmwareSource {
    pub fn short_label(&self) -> &'static str {
        match self {
            Self::Embedded => "Built into app",
            Self::AppStorage(_) => "Saved in app",
            Self::Workspace(_) => "Local folder",
        }
    }
}

/// A verified firmware image paired with where it was resolved from.
#[derive(Clone, Debug)]
pub struct FirmwareCandidate {
    pub parsed: ParsedIap,
    pub source: FirmwareSource,
}

fn decode_bcd_byte(b: u8) -> u16 {
    let hi = b >> 4;
    let lo = b & 0x0F;
    if hi <= 9 && lo <= 9 {
        (hi as u16) * 10 + (lo as u16)
    } else {
        b as u16
    }
}

/// Decode `IapFileInfo` BCD `(ver_major, ver_minor)` into a sortable `(major, minor)` pair
/// (e.g. `0x02, 0x11 -> (2, 11)`, `0x02, 0x09 -> (2, 9)`, `0x02, 0x10 -> (2, 10)`).
pub fn bcd_version_key(major: u8, minor: u8) -> (u16, u16) {
    (decode_bcd_byte(major), decode_bcd_byte(minor))
}

/// Parse a release version tag such as `"v2.11"`, `"2.11"`, or `"v2.10.1"` into `(major, minor)`.
pub fn parse_version_tag(tag: &str) -> Option<(u16, u16)> {
    let s = tag.trim().trim_start_matches(['v', 'V']);
    let mut parts = s.split('.');
    let maj_str = parts.next()?;
    let min_raw = parts.next()?;
    let min_digits: String = min_raw.chars().take_while(|c| c.is_ascii_digit()).collect();
    if maj_str.is_empty() || min_digits.is_empty() {
        return None;
    }
    let maj = maj_str.parse::<u16>().ok()?;
    let min = min_digits.parse::<u16>().ok()?;
    Some((maj, min))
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

    /// Verify raw `.bin` bytes offline for this slot and persist them to
    /// `%APPDATA%\Leiifa60-HE\firmware\`. Invalid or tampered images are rejected
    /// before touching disk.
    pub fn import_verified_bytes(self, bytes: &[u8]) -> Result<(PathBuf, ParsedIap)> {
        let dst = self
            .app_storage_path()
            .ok_or_else(|| anyhow!("Could not locate %APPDATA% folder to store firmware"))?;
        let parsed = parse_and_verify_bytes(bytes, self.is_custom(), dst.clone())?;
        atomic_write(&dst, bytes).with_context(|| format!("write {}", dst.display()))?;
        Ok((dst, parsed))
    }

    /// Verify a user-selected `.bin` offline for this slot and copy it into the app's
    /// local firmware storage (`%APPDATA%\Leiifa60-HE\firmware\`).
    pub fn import_verified(self, src: &Path) -> Result<(PathBuf, ParsedIap)> {
        let bytes = fs::read(src).with_context(|| format!("reading {}", src.display()))?;
        self.import_verified_bytes(&bytes)
    }

    /// Default relative path inside the repository workspace.
    pub fn default_rel_path(self) -> &'static str {
        match self {
            FirmwareSlot::StockHe101 => "research/firmware/stock/MAD60HE_V2_Ultra_V101_stock.bin",
            FirmwareSlot::CustomLibhmk => "firmware/builds/mad60he-v2-stage4-rgb-iap.bin",
        }
    }

    fn locate_workspace(self) -> Option<PathBuf> {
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

    /// Locate the firmware file: checks user-imported `%APPDATA%\Leiifa60-HE\firmware\`
    /// first, then falls back to workspace/exe-relative paths.
    pub fn locate(self) -> Option<PathBuf> {
        if let Some(app_p) = self.app_storage_path()
            && app_p.is_file()
        {
            return Some(app_p);
        }
        self.locate_workspace()
    }

    /// Resolve the best verified firmware candidate for this slot.
    ///
    /// - `StockHe101`: checks `%APPDATA%` then workspace/exe-relative (never embedded).
    /// - `CustomLibhmk`: checks embedded v2.14, `%APPDATA%`, and workspace/exe-relative,
    ///   picking the highest verified `bcd_version_key` (on exact version tie, prefers
    ///   `Embedded` over `Workspace` over `AppStorage` so an upgraded `.exe` cleanly
    ///   supersedes a same-version cached file).
    pub fn resolve_best(self) -> Option<FirmwareCandidate> {
        if !self.is_custom() {
            if let Some(app_p) = self.app_storage_path()
                && app_p.is_file()
                && let Ok(parsed) = parse_and_verify_file(&app_p, false)
            {
                return Some(FirmwareCandidate {
                    parsed,
                    source: FirmwareSource::AppStorage(app_p),
                });
            }
            if let Some(ws_p) = self.locate_workspace()
                && let Ok(parsed) = parse_and_verify_file(&ws_p, false)
            {
                return Some(FirmwareCandidate {
                    parsed,
                    source: FirmwareSource::Workspace(ws_p),
                });
            }
            return None;
        }

        let mut candidates: Vec<(u8, FirmwareCandidate)> = Vec::new();
        if let Ok(parsed) = parse_and_verify_bytes(
            EMBEDDED_CUSTOM_IAP,
            true,
            PathBuf::from("embedded:mad60he-v2-stage4-rgb-iap.bin"),
        ) {
            candidates.push((
                2,
                FirmwareCandidate {
                    parsed,
                    source: FirmwareSource::Embedded,
                },
            ));
        }
        if let Some(ws_p) = self.locate_workspace()
            && let Ok(parsed) = parse_and_verify_file(&ws_p, true)
        {
            candidates.push((
                1,
                FirmwareCandidate {
                    parsed,
                    source: FirmwareSource::Workspace(ws_p),
                },
            ));
        }
        if let Some(app_p) = self.app_storage_path()
            && app_p.is_file()
            && let Ok(parsed) = parse_and_verify_file(&app_p, true)
        {
            candidates.push((
                0,
                FirmwareCandidate {
                    parsed,
                    source: FirmwareSource::AppStorage(app_p),
                },
            ));
        }
        candidates
            .into_iter()
            .max_by_key(|(prio, cand)| {
                (
                    bcd_version_key(cand.parsed.ver_major, cand.parsed.ver_minor),
                    *prio,
                )
            })
            .map(|(_, cand)| cand)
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
pub fn parse_and_verify_bytes(bytes: &[u8], custom: bool, label: PathBuf) -> Result<ParsedIap> {
    let raw = bytes;
    let is_custom = custom;
    let path = label;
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

    let le_u32 = |buf: &[u8], off: usize| u32::from_le_bytes(buf[off..off + 4].try_into().unwrap());
    let (msp, reset, nmi, hardfault, memmanage, busfault, usagefault) = (
        le_u32(&payload, 0), le_u32(&payload, 4), le_u32(&payload, 8), le_u32(&payload, 12),
        le_u32(&payload, 16), le_u32(&payload, 20), le_u32(&payload, 24),
    );
    let app_end = APP_BASE + fw_len as u32;
    let max_msp = if is_custom { SRAM_CUSTOM_TOP } else { SRAM_END_96K };

    if !(SRAM_MIN_MSP..=max_msp).contains(&msp) || (msp & 7) != 0 {
        bail!("invalid initial MSP 0x{msp:08X} (must be 8-byte aligned inside [0x{SRAM_MIN_MSP:08X}..0x{max_msp:08X}])");
    }
    let vectors = [
        ("Reset_Handler", reset, false),
        ("NMI_Handler", nmi, true),
        ("HardFault_Handler", hardfault, true),
        ("MemManage_Handler", memmanage, true),
        ("BusFault_Handler", busfault, true),
        ("UsageFault_Handler", usagefault, true),
    ];
    for (name, vec, check_loop) in vectors {
        let addr = vec & !1;
        if (vec & 1) == 0 || !(APP_BASE..app_end).contains(&addr) {
            bail!("invalid {name} vector 0x{vec:08X} for app base 0x{APP_BASE:08X}");
        }
        if is_custom {
            // Every startup + fault handler must reside in Page 0 and NOT be `b .` (0xE7FE)
            if addr >= APP_BASE + PAGE_SIZE as u32 {
                bail!("{name} at 0x{addr:08X} is outside Page 0");
            }
            if check_loop {
                let off = (addr - APP_BASE) as usize;
                if off + 1 >= payload.len() {
                    bail!("{name} at 0x{addr:08X} extends past payload end");
                }
                if u16::from_le_bytes([payload[off], payload[off + 1]]) == 0xE7FE {
                    bail!("{name} starts with infinite loop `b .` (0xE7FE)");
                }
            }
        }
    }

    let mut page0_crc32 = None;
    if is_custom {
        // Verify Page-0 MD60 power-outage self-CRC32 header
        let p0_end = PAGE_SIZE.min(payload.len());
        let hdr_off = payload[..p0_end]
            .windows(4)
            .position(|w| w == b"MD60")
            .ok_or_else(|| anyhow!("missing Page-0 MD60 self-CRC32 header"))?;
        if hdr_off + 16 > p0_end {
            bail!("MD60 header crosses Page 0 boundary");
        }
        let hdr_len = le_u32(&payload, hdr_off + 4) as usize;
        let hdr_crc = le_u32(&payload, hdr_off + 8);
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
pub fn parse_and_verify_file(path: &Path, custom: bool) -> Result<ParsedIap> {
    let raw = fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    parse_and_verify_bytes(&raw, custom, path.to_path_buf())
}

/// Summary of the latest GitHub release for `Leiifa/Leiifa60-HE`.
#[derive(Clone, Debug)]
pub struct ReleaseCheck {
    pub tag: String,
    pub release_url: String,
    pub firmware_asset_name: Option<String>,
    pub firmware_asset_url: Option<String>,
    pub release_version: Option<(u16, u16)>,
    pub summary: String,
}

/// Parse a GitHub Releases API JSON response into [`ReleaseCheck`].
pub fn parse_github_release_json(json: &str) -> Result<ReleaseCheck> {
    let v: serde_json::Value =
        serde_json::from_str(json).context("parsing GitHub release JSON")?;
    let tag = v
        .get("tag_name")
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("GitHub release response missing tag_name"))?
        .to_string();
    let release_url = v
        .get("html_url")
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(GITHUB_RELEASES_URL)
        .to_string();

    let mut preferred: Option<(String, String)> = None;
    let mut fallback: Option<(String, String)> = None;
    if let Some(assets) = v.get("assets").and_then(|x| x.as_array()) {
        for asset in assets {
            let Some(name) = asset.get("name").and_then(|x| x.as_str()) else {
                continue;
            };
            let Some(url) = asset.get("browser_download_url").and_then(|x| x.as_str()) else {
                continue;
            };
            let lower = name.to_ascii_lowercase();
            if lower.ends_with("-iap.bin") {
                if lower.contains("stage4-rgb") && preferred.is_none() {
                    preferred = Some((name.to_string(), url.to_string()));
                } else if fallback.is_none() {
                    fallback = Some((name.to_string(), url.to_string()));
                }
            }
        }
    }
    let (firmware_asset_name, firmware_asset_url) = match preferred.or(fallback) {
        Some((n, u)) => (Some(n), Some(u)),
        None => (None, None),
    };

    let release_version = parse_version_tag(&tag);
    let summary = v
        .get("body")
        .and_then(|x| x.as_str())
        .and_then(|b| b.lines().map(str::trim).find(|l| !l.is_empty()))
        .unwrap_or("Latest GitHub release")
        .to_string();

    Ok(ReleaseCheck {
        tag,
        release_url,
        firmware_asset_name,
        firmware_asset_url,
        release_version,
        summary,
    })
}

fn parse_allowed_https_url(url: &str) -> Result<(String, u16, String)> {
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| anyhow!("URL must start with https://"))?;
    if rest.chars().any(|c| c.is_control() || c.is_whitespace()) {
        bail!("URL contains invalid whitespace or control characters");
    }
    let (authority, path_raw) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    if authority.is_empty() || authority.contains('@') {
        bail!("invalid HTTPS host authority");
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h, p.parse::<u16>().context("invalid HTTPS port")?),
        None => (authority, 443),
    };
    if !ALLOWED_GITHUB_HOSTS
        .iter()
        .any(|allowed| host.eq_ignore_ascii_case(allowed))
    {
        bail!("refused to connect to untrusted host {host:?}");
    }
    let path = path_raw.split('#').next().unwrap_or("/");
    Ok((host.to_string(), port, path.to_string()))
}

fn resolve_redirect_url(current_url: &str, location: &str) -> Result<String> {
    let loc = location.trim();
    if loc.is_empty() {
        bail!("empty HTTP redirect Location header");
    }
    let candidate = if loc.starts_with("https://") || loc.starts_with("http://") {
        loc.to_string()
    } else if loc.starts_with("//") {
        format!("https:{loc}")
    } else if loc.starts_with('/') {
        let (host, port, _) = parse_allowed_https_url(current_url)?;
        if port == 443 {
            format!("https://{host}{loc}")
        } else {
            format!("https://{host}:{port}{loc}")
        }
    } else {
        bail!("unsupported redirect Location {loc:?}");
    };
    let _ = parse_allowed_https_url(&candidate)?;
    Ok(candidate)
}

#[cfg(windows)]
mod win_http {
    use super::*;
    use core::ffi::c_void;

    type HInternet = *mut c_void;

    const WINHTTP_ACCESS_TYPE_DEFAULT_PROXY: u32 = 0;
    const WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY: u32 = 4;
    const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;
    const WINHTTP_QUERY_STATUS_CODE: u32 = 19;
    const WINHTTP_QUERY_LOCATION: u32 = 33;
    const WINHTTP_QUERY_FLAG_NUMBER: u32 = 0x2000_0000;
    const WINHTTP_OPTION_REDIRECT_POLICY: u32 = 88;
    const WINHTTP_OPTION_REDIRECT_POLICY_NEVER: u32 = 0;
    const MAX_REDIRECTS: usize = 5;

    #[link(name = "winhttp")]
    unsafe extern "system" {
        fn WinHttpOpen(
            psz_agent_w: *const u16,
            dw_access_type: u32,
            psz_proxy_w: *const u16,
            psz_proxy_bypass_w: *const u16,
            dw_flags: u32,
        ) -> HInternet;
        fn WinHttpSetTimeouts(
            h_internet: HInternet,
            n_resolve_timeout: i32,
            n_connect_timeout: i32,
            n_send_timeout: i32,
            n_receive_timeout: i32,
        ) -> i32;
        fn WinHttpSetOption(
            h_internet: HInternet,
            dw_option: u32,
            lp_buffer: *const c_void,
            dw_buffer_length: u32,
        ) -> i32;
        fn WinHttpConnect(
            h_session: HInternet,
            pswz_server_name: *const u16,
            n_server_port: u16,
            dw_reserved: u32,
        ) -> HInternet;
        fn WinHttpOpenRequest(
            h_connect: HInternet,
            pwsz_verb: *const u16,
            pwsz_object_name: *const u16,
            pwsz_version: *const u16,
            pwsz_referrer: *const u16,
            ppwsz_accept_types: *const *const u16,
            dw_flags: u32,
        ) -> HInternet;
        fn WinHttpSendRequest(
            h_request: HInternet,
            lpsz_headers: *const u16,
            dw_headers_length: u32,
            lp_optional: *const c_void,
            dw_optional_length: u32,
            dw_total_length: u32,
            dw_context: usize,
        ) -> i32;
        fn WinHttpReceiveResponse(h_request: HInternet, lp_reserved: *mut c_void) -> i32;
        fn WinHttpQueryHeaders(
            h_request: HInternet,
            dw_info_level: u32,
            pwsz_name: *const u16,
            lp_buffer: *mut c_void,
            lpdw_buffer_length: *mut u32,
            lpdw_index: *mut u32,
        ) -> i32;
        fn WinHttpReadData(
            h_request: HInternet,
            lp_buffer: *mut c_void,
            dw_number_of_bytes_to_read: u32,
            lpdw_number_of_bytes_read: *mut u32,
        ) -> i32;
        fn WinHttpCloseHandle(h_internet: HInternet) -> i32;
    }

    struct Handle(HInternet);

    impl Drop for Handle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    WinHttpCloseHandle(self.0);
                }
            }
        }
    }

    fn to_wide_null(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(core::iter::once(0)).collect()
    }

    fn query_location_header(req: HInternet) -> Result<String> {
        let mut buf = vec![0u16; 4096];
        let mut byte_len = (buf.len() * core::mem::size_of::<u16>()) as u32;
        if unsafe {
            WinHttpQueryHeaders(
                req,
                WINHTTP_QUERY_LOCATION,
                core::ptr::null(),
                buf.as_mut_ptr().cast(),
                &mut byte_len,
                core::ptr::null_mut(),
            )
        } == 0
        {
            bail!(
                "WinHttpQueryHeaders(Location) failed ({})",
                std::io::Error::last_os_error()
            );
        }
        let u16_len = (byte_len as usize) / core::mem::size_of::<u16>();
        let slice = &buf[..u16_len.min(buf.len())];
        let trimmed_len = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
        String::from_utf16(&slice[..trimmed_len]).context("invalid UTF-16 Location header")
    }

    pub fn https_get(url: &str, extra_headers: Option<&str>) -> Result<Vec<u8>> {
        let agent = to_wide_null("Leiifa60-HE");
        let raw_session = unsafe {
            let h = WinHttpOpen(
                agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                core::ptr::null(),
                core::ptr::null(),
                0,
            );
            if h.is_null() {
                WinHttpOpen(
                    agent.as_ptr(),
                    WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                    core::ptr::null(),
                    core::ptr::null(),
                    0,
                )
            } else {
                h
            }
        };
        if raw_session.is_null() {
            bail!(
                "WinHttpOpen failed ({})",
                std::io::Error::last_os_error()
            );
        }
        let session = Handle(raw_session);
        unsafe {
            WinHttpSetTimeouts(
                session.0,
                HTTP_TIMEOUT_MS,
                HTTP_TIMEOUT_MS,
                HTTP_TIMEOUT_MS,
                HTTP_TIMEOUT_MS,
            );
        }
        let policy = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
        if unsafe {
            WinHttpSetOption(
                session.0,
                WINHTTP_OPTION_REDIRECT_POLICY,
                (&policy as *const u32).cast(),
                core::mem::size_of::<u32>() as u32,
            )
        } == 0
        {
            bail!(
                "WinHttpSetOption(REDIRECT_POLICY_NEVER) failed ({})",
                std::io::Error::last_os_error()
            );
        }

        let verb_w = to_wide_null("GET");
        let headers_w = extra_headers.map(to_wide_null);
        let (hdr_ptr, hdr_len) = match &headers_w {
            Some(w) => (w.as_ptr(), (w.len() - 1) as u32),
            None => (core::ptr::null(), 0),
        };

        let mut current_url = url.to_string();
        for hop in 0..=MAX_REDIRECTS {
            let (host, port, path) = parse_allowed_https_url(&current_url)?;
            let host_w = to_wide_null(&host);
            let raw_conn = unsafe { WinHttpConnect(session.0, host_w.as_ptr(), port, 0) };
            if raw_conn.is_null() {
                bail!(
                    "WinHttpConnect({host}) failed ({})",
                    std::io::Error::last_os_error()
                );
            }
            let conn = Handle(raw_conn);

            let path_w = to_wide_null(&path);
            let raw_req = unsafe {
                WinHttpOpenRequest(
                    conn.0,
                    verb_w.as_ptr(),
                    path_w.as_ptr(),
                    core::ptr::null(),
                    core::ptr::null(),
                    core::ptr::null(),
                    WINHTTP_FLAG_SECURE,
                )
            };
            if raw_req.is_null() {
                bail!(
                    "WinHttpOpenRequest failed ({})",
                    std::io::Error::last_os_error()
                );
            }
            let req = Handle(raw_req);

            if unsafe { WinHttpSendRequest(req.0, hdr_ptr, hdr_len, core::ptr::null(), 0, 0, 0) } == 0 {
                bail!(
                    "HTTPS request to {host} failed ({})",
                    std::io::Error::last_os_error()
                );
            }
            if unsafe { WinHttpReceiveResponse(req.0, core::ptr::null_mut()) } == 0 {
                bail!(
                    "HTTPS response from {host} failed ({})",
                    std::io::Error::last_os_error()
                );
            }

            let mut status_code: u32 = 0;
            let mut status_len = core::mem::size_of::<u32>() as u32;
            if unsafe {
                WinHttpQueryHeaders(
                    req.0,
                    WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                    core::ptr::null(),
                    (&mut status_code as *mut u32).cast(),
                    &mut status_len,
                    core::ptr::null_mut(),
                )
            } == 0
            {
                bail!(
                    "WinHttpQueryHeaders failed ({})",
                    std::io::Error::last_os_error()
                );
            }
            if matches!(status_code, 301 | 302 | 303 | 307 | 308) {
                if hop == MAX_REDIRECTS {
                    bail!("too many HTTPS redirects (>{MAX_REDIRECTS})");
                }
                let loc = query_location_header(req.0)?;
                current_url = resolve_redirect_url(&current_url, &loc)?;
                continue;
            }
            if status_code != 200 {
                bail!("GitHub returned HTTP {status_code}");
            }

            let mut out = Vec::new();
            let mut buf = [0u8; 8192];
            loop {
                let mut n_read: u32 = 0;
                if unsafe {
                    WinHttpReadData(
                        req.0,
                        buf.as_mut_ptr().cast(),
                        buf.len() as u32,
                        &mut n_read,
                    )
                } == 0
                {
                    bail!(
                        "WinHttpReadData failed ({})",
                        std::io::Error::last_os_error()
                    );
                }
                if n_read == 0 {
                    break;
                }
                let n = n_read as usize;
                if out.len().saturating_add(n) > MAX_HTTP_RESPONSE_BYTES {
                    bail!("download exceeded 256 KB safety limit");
                }
                out.extend_from_slice(&buf[..n]);
            }
            return Ok(out);
        }
        bail!("too many HTTPS redirects (>{MAX_REDIRECTS})")
    }
}

/// Query GitHub Releases API for the latest `Leiifa/Leiifa60-HE` release.
pub fn check_latest_github_release() -> Result<ReleaseCheck> {
    #[cfg(windows)]
    {
        let body = win_http::https_get(
            GITHUB_RELEASES_API_URL,
            Some("Accept: application/vnd.github+json\r\n"),
        )?;
        let json = String::from_utf8(body).context("GitHub release response is not valid UTF-8")?;
        parse_github_release_json(&json)
    }
    #[cfg(not(windows))]
    {
        bail!("Online update check is supported on Windows")
    }
}

/// Download a custom firmware `.bin` asset from an allowed GitHub HTTPS URL,
/// verify its `IapFileInfo` checksum + Cortex-M4 vectors + Page-0 `MD60` CRC32,
/// and import it into `%APPDATA%\Leiifa60-HE\firmware\custom.bin`.
pub fn download_and_import_custom_firmware(url: &str) -> Result<(PathBuf, ParsedIap)> {
    let _ = parse_allowed_https_url(url)?;
    #[cfg(windows)]
    {
        let bytes = win_http::https_get(url, Some("Accept: application/octet-stream\r\n"))?;
        FirmwareSlot::CustomLibhmk.import_verified_bytes(&bytes)
    }
    #[cfg(not(windows))]
    {
        let _ = url;
        bail!("Online update check is supported on Windows")
    }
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

    let deadline = Instant::now() + Duration::from_millis(timeout_ms.max(1) as u64);
    let mut inp = [0u8; 65];
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            bail!("timeout waiting for 0xAA IAP reply");
        }
        let wait_ms = left.as_millis().clamp(1, i32::MAX as u128) as i32;
        let n = dev.read_timeout(&mut inp, wait_ms).context("HID read from 373B:210D failed")?;
        if n == 0 {
            continue;
        }
        let slice = if n == 65 && inp[0] == 0x00 { &inp[1..65] } else { &inp[..64.min(n)] };
        if !slice.is_empty() && slice[0] == 0xAA {
            let mut reply = [0u8; 64];
            reply[..slice.len()].copy_from_slice(slice);
            return Ok(reply);
        }
    }
}

fn find_hid(api: &HidApi, vid: u16, pid: u16, page: u16, usage: u16) -> Option<&hidapi::DeviceInfo> {
    api.device_list().find(|d| d.vendor_id() == vid && d.product_id() == pid && d.usage_page() == page && d.usage() == usage)
}

fn send_iap_header_cmd(dev: &HidDevice, cmd: u8, page_count: u32, timeout_ms: i32, label: &str) -> Result<()> {
    let mut pkt = [0u8; 64];
    pkt[0] = 0xAA;
    pkt[1] = cmd;
    pkt[2..6].copy_from_slice(&page_count.to_be_bytes());
    pkt[6..10].copy_from_slice(&APP_BASE.to_be_bytes());
    let rep = send_iap_packet(dev, &mut pkt, timeout_ms).with_context(|| label.to_string())?;
    if rep[0] != 0xAA || rep[1] != cmd {
        bail!("{label} unexpected reply {:02X} {:02X}", rep[0], rep[1]);
    }
    Ok(())
}

/// Command the currently connected keyboard (either Custom `libhmk` `373B:1123`
/// or Stock HE 1.01 `373B:1122`) to jump cleanly into DuckBread IAP (`373B:210D`).
/// If already in `373B:210D`, returns `Ok(())` immediately.
pub fn enter_duckbread_iap() -> Result<()> {
    let api = HidApi::new().context("init hidapi")?;
    if api.device_list().any(|d| d.vendor_id() == BOOT_VID && d.product_id() == BOOT_PID) {
        return Ok(());
    }
    if let Some(info) = find_hid(&api, NORMAL_VID, LIBHMK_PID, LIBHMK_USAGE_PAGE, LIBHMK_USAGE) {
        let dev = info.open_device(&api).context("opening libhmk Raw HID")?;
        let mut out = [0u8; 65];
        out[1] = 0x02; // COMMAND_BOOTLOADER
        dev.write(&out).context("sending libhmk COMMAND_BOOTLOADER")?;
        return Ok(());
    }
    if let Some(info) = find_hid(&api, NORMAL_VID, NORMAL_PID, CFG_USAGE_PAGE, CFG_USAGE) {
        let dev = info.open_device(&api).context("opening stock HE 1.01 config HID")?;
        let mut out = [0u8; 33];
        out[1..5].copy_from_slice(&[0x96, 0x96, 0x96, 0x98]); // DuckBread IAP jump
        dev.write(&out).context("sending stock IAP jump 96 96 96 98")?;
        return Ok(());
    }
    bail!("No MAD60 HE V2 (stock 373B:1122, custom 373B:1123, or bootloader 373B:210D) found")
}

/// Wait up to `timeout` for the DuckBread IAP (`373B:210D`, `0x00FF/0x0001`) interface to enumerate.
pub fn wait_for_iap(timeout: Duration) -> Result<()> {
    let start = Instant::now();
    let mut api = HidApi::new().ok();
    while start.elapsed() < timeout {
        if api.is_none() {
            api = HidApi::new().ok();
        }
        if let Some(a) = api.as_mut()
            && a.refresh_devices().is_ok()
            && find_hid(a, BOOT_VID, BOOT_PID, IAP_USAGE_PAGE, IAP_USAGE).is_some()
        {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(200));
    }
    bail!("Timed out waiting for DuckBread IAP bootloader (373B:210D 0x00FF/0x0001)")
}

/// Flash a verified [`ParsedIap`] image over `373B:210D`, reporting human-readable
/// progress messages via `on_progress`.
pub fn flash_iap_with_progress(iap: &ParsedIap, mut on_progress: impl FnMut(&str)) -> Result<()> {
    let power_msg = check_power_safety()?;
    on_progress(&format!("Power check OK: {power_msg}"));
    let _no_sleep = SleepInhibitor::acquire();

    let api = HidApi::new()?;
    let info = find_hid(&api, BOOT_VID, BOOT_PID, IAP_USAGE_PAGE, IAP_USAGE)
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
    on_progress(&format!("Opened bootloader · flashing {} B ({page_count} pages) to 0x{APP_BASE:08X}…", iap.payload.len()));
    thread::sleep(Duration::from_millis(1200));

    // 1. AA 01: Init, 2. AA 02: Erase
    send_iap_header_cmd(&dev, 0x01, page_count, 3000, "AA 01 Init")?;
    send_iap_header_cmd(&dev, 0x02, page_count, 5000, "AA 02 Erase")?;
    on_progress(&format!("Erasing {page_count} app pages (bootloader untouched)…"));
    thread::sleep(Duration::from_millis((page_count as u64) * 20));

    // 3. AA 03: Write pages in 54-byte chunks
    let mut pkt = [0u8; 64];
    for page_idx in 0..(page_count as usize) {
        let page_start = page_idx * PAGE_SIZE;
        let page_slice = &iap.payload[page_start..(page_start + PAGE_SIZE).min(iap.payload.len())];
        let chunks = page_slice.len().div_ceil(CHUNK_SIZE);
        for chunk_idx in 0..chunks {
            let off_in_page = chunk_idx * CHUNK_SIZE;
            let chunk = &page_slice[off_in_page..(off_in_page + CHUNK_SIZE).min(page_slice.len())];
            let abs_addr = APP_BASE + (page_start + off_in_page) as u32;
            pkt.fill(0);
            pkt[0] = 0xAA;
            pkt[1] = 0x03;
            pkt[2..6].copy_from_slice(&abs_addr.to_be_bytes());
            pkt[6] = chunk_idx as u8;
            pkt[7] = chunk.len() as u8;
            pkt[8] = u8::from(chunk_idx + 1 == chunks);
            pkt[9..9 + chunk.len()].copy_from_slice(chunk);

            let reply = send_iap_packet(&dev, &mut pkt, 3000)
                .with_context(|| format!("AA 03 write failed at page {page_idx} chunk {chunk_idx} (0x{abs_addr:08X})"))?;
            if reply[1] != 0x03 || reply[63] != pkt[63] {
                bail!("Write ACK mismatch at 0x{abs_addr:08X}: sent cmd 0x03 or=0x{:02X}, recv cmd 0x{:02X} or=0x{:02X}", pkt[63], reply[1], reply[63]);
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

    fn pack_iap_container(payload: &[u8]) -> Vec<u8> {
        let mut c = Vec::with_capacity(payload.len() + 18);
        c.extend_from_slice(&NORMAL_VID.to_be_bytes());
        c.extend_from_slice(&NORMAL_PID.to_be_bytes());
        c.extend_from_slice(&BOOT_VID.to_be_bytes());
        c.extend_from_slice(&BOOT_PID.to_be_bytes());
        c.extend_from_slice(&[2, 2]);
        c.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        c.extend_from_slice(payload);
        let sum = payload.iter().fold(0u32, |a, &b| a.wrapping_add(b as u32));
        c.extend_from_slice(&CHECKSUM_SEED.wrapping_sub(sum).to_be_bytes());
        c
    }

    fn make_synthetic_custom(corrupt_crc: bool, bad_hardfault: bool) -> Vec<u8> {
        let mut payload = vec![0u8; 4096];
        payload[0..4].copy_from_slice(&0x2001_7FF0u32.to_le_bytes());
        payload[4..8].copy_from_slice(&0x0801_0201u32.to_le_bytes());
        for i in 2..7 {
            let addr = APP_BASE + 0x220 + (i as u32) * 4 + 1;
            payload[i * 4..i * 4 + 4].copy_from_slice(&addr.to_le_bytes());
        }
        if bad_hardfault {
            payload[0x22C..0x22E].copy_from_slice(&0xE7FEu16.to_le_bytes());
        }
        payload[0x1E0..0x1E4].copy_from_slice(b"MD60");
        let crc = crc32_ieee(&payload) ^ u32::from(corrupt_crc);
        let plen = payload.len() as u32;
        payload[0x1E4..0x1E8].copy_from_slice(&plen.to_le_bytes());
        payload[0x1E8..0x1EC].copy_from_slice(&crc.to_le_bytes());
        pack_iap_container(&payload)
    }

    #[test]
    fn valid_synthetic_custom_passes() {
        let parsed = parse_and_verify_bytes(&make_synthetic_custom(false, false), true, PathBuf::from("test.bin")).unwrap();
        assert_eq!(parsed.page_count(), 2);
        assert!(parsed.page0_crc32.is_some());
    }

    #[test]
    fn rejects_corrupt_page0_crc() {
        let err = parse_and_verify_bytes(&make_synthetic_custom(true, false), true, PathBuf::from("test.bin")).unwrap_err();
        assert!(format!("{err:#}").contains("MD60 Page-0 self-CRC32 mismatch"));
    }

    #[test]
    fn rejects_infinite_loop_hardfault() {
        let err = parse_and_verify_bytes(&make_synthetic_custom(false, true), true, PathBuf::from("test.bin")).unwrap_err();
        assert!(format!("{err:#}").contains("infinite loop"));
    }

    #[test]
    fn rejects_odd_length_boundary_vector_without_panicking() {
        let mut payload = vec![0x00u8; 0x201]; // odd length >= 0x200
        payload[0..4].copy_from_slice(&0x2001_7F00u32.to_le_bytes());
        // Reset_Handler inside payload; HardFault points to the final single byte (off = 0x200)
        payload[4..8].copy_from_slice(&(APP_BASE + 0x41).to_le_bytes());
        for i in 0..5 {
            let v = if i == 1 { APP_BASE + 0x201 } else { APP_BASE + 0x51 };
            payload[8 + i * 4..12 + i * 4].copy_from_slice(&v.to_le_bytes());
        }
        let err = parse_and_verify_bytes(&pack_iap_container(&payload), true, PathBuf::from("odd.bin")).unwrap_err();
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

    #[test]
    fn embedded_custom_firmware_passes_full_verification() {
        assert_eq!(EMBEDDED_CUSTOM_IAP.len(), 59_626);
        let parsed = parse_and_verify_bytes(
            EMBEDDED_CUSTOM_IAP,
            true,
            PathBuf::from("embedded:mad60he-v2-stage4-rgb-iap.bin"),
        )
        .expect("embedded v2.14 custom firmware must pass full verification");
        assert_eq!(parsed.ver_major, 0x02);
        assert_eq!(parsed.ver_minor, 0x14);
        assert_eq!(parsed.version_string(), "2.14");
        assert_eq!(bcd_version_key(parsed.ver_major, parsed.ver_minor), (2, 14));
        assert_eq!(parsed.payload.len(), 59_608);
        assert_eq!(parsed.page_count(), 30);
        assert_eq!(parsed.checksum, 0x54F7_C5AC);
        assert_eq!(parsed.page0_crc32, Some(0xF529_6AB9));
    }

    #[test]
    fn bcd_version_and_tag_parsing() {
        assert_eq!(bcd_version_key(0x02, 0x09), (2, 9));
        assert_eq!(bcd_version_key(0x02, 0x10), (2, 10));
        assert_eq!(bcd_version_key(0x02, 0x11), (2, 11));
        assert_eq!(bcd_version_key(0x02, 0x12), (2, 12));
        assert_eq!(bcd_version_key(0x02, 0x13), (2, 13));
        assert_eq!(bcd_version_key(0x02, 0x14), (2, 14));
        assert!(bcd_version_key(0x02, 0x14) > bcd_version_key(0x02, 0x13));
        assert!(bcd_version_key(0x02, 0x13) > bcd_version_key(0x02, 0x12));
        assert!(bcd_version_key(0x02, 0x12) > bcd_version_key(0x02, 0x11));
        assert!(bcd_version_key(0x02, 0x11) > bcd_version_key(0x02, 0x10));
        assert!(bcd_version_key(0x02, 0x10) > bcd_version_key(0x02, 0x09));

        assert_eq!(parse_version_tag("v2.14"), Some((2, 14)));
        assert_eq!(parse_version_tag("v2.11"), Some((2, 11)));
        assert_eq!(parse_version_tag("2.11"), Some((2, 11)));
        assert_eq!(parse_version_tag("v2.10.1"), Some((2, 10)));
        assert_eq!(parse_version_tag("V2.09-beta"), Some((2, 9)));
        assert_eq!(parse_version_tag(""), None);
        assert_eq!(parse_version_tag("v2"), None);
        assert_eq!(parse_version_tag("latest"), None);
    }

    #[test]
    fn parse_github_release_json_extracts_iap_asset() {
        let sample = r#"{
            "tag_name": "v2.12",
            "html_url": "https://github.com/Leiifa/Leiifa60-HE/releases/tag/v2.12",
            "body": "\nBoard Health Telemetry & Embedded Portable Firmware\nSecond line details",
            "assets": [
                {
                    "name": "leiifa60-he.exe",
                    "browser_download_url": "https://github.com/Leiifa/Leiifa60-HE/releases/download/v2.12/leiifa60-he.exe"
                },
                {
                    "name": "mad60he-v2-stage4-rgb-iap.bin",
                    "browser_download_url": "https://github.com/Leiifa/Leiifa60-HE/releases/download/v2.12/mad60he-v2-stage4-rgb-iap.bin"
                }
            ]
        }"#;
        let rc = parse_github_release_json(sample).unwrap();
        assert_eq!(rc.tag, "v2.12");
        assert_eq!(rc.release_url, "https://github.com/Leiifa/Leiifa60-HE/releases/tag/v2.12");
        assert_eq!(rc.firmware_asset_name.as_deref(), Some("mad60he-v2-stage4-rgb-iap.bin"));
        assert_eq!(
            rc.firmware_asset_url.as_deref(),
            Some("https://github.com/Leiifa/Leiifa60-HE/releases/download/v2.12/mad60he-v2-stage4-rgb-iap.bin")
        );
        assert_eq!(rc.release_version, Some((2, 12)));
        assert_eq!(rc.summary, "Board Health Telemetry & Embedded Portable Firmware");

        // Fallback to any -iap.bin asset and default release URL when html_url is omitted
        let fallback_json = r#"{
            "tag_name": "v2.13",
            "assets": [
                {
                    "name": "custom-alt-iap.bin",
                    "browser_download_url": "https://github.com/Leiifa/Leiifa60-HE/releases/download/v2.13/custom-alt-iap.bin"
                }
            ]
        }"#;
        let rc2 = parse_github_release_json(fallback_json).unwrap();
        assert_eq!(rc2.release_url, GITHUB_RELEASES_URL);
        assert_eq!(rc2.firmware_asset_name.as_deref(), Some("custom-alt-iap.bin"));
        assert_eq!(rc2.summary, "Latest GitHub release");

        // URL host allowlist checks
        assert!(parse_allowed_https_url("https://api.github.com/repos/Leiifa/Leiifa60-HE/releases/latest").is_ok());
        assert!(parse_allowed_https_url("https://release-assets.githubusercontent.com/a/b?x=1").is_ok());
        assert!(parse_allowed_https_url("http://github.com/Leiifa/Leiifa60-HE").is_err());
        assert!(parse_allowed_https_url("https://evil.example.com/firmware.bin").is_err());

        // Manual redirect target validation
        assert_eq!(
            resolve_redirect_url(
                "https://github.com/Leiifa/Leiifa60-HE/releases/download/v2.12/fw.bin",
                "https://objects.githubusercontent.com/github-production-release-asset/123"
            )
            .unwrap(),
            "https://objects.githubusercontent.com/github-production-release-asset/123"
        );
        assert_eq!(
            resolve_redirect_url("https://github.com/a/b", "/c/d").unwrap(),
            "https://github.com/c/d"
        );
        assert!(resolve_redirect_url("https://github.com/a/b", "http://objects.githubusercontent.com/x").is_err());
        assert!(resolve_redirect_url("https://github.com/a/b", "https://evil.example/fw.bin").is_err());
    }

    #[test]
    fn atomic_write_creates_and_replaces_existing_file() {
        let dir = std::env::temp_dir().join(format!("madctl_atomic_test_{}", std::process::id()));
        let path = dir.join("config.json");
        atomic_write(&path, b"{\"v\":1}").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"{\"v\":1}");
        atomic_write(&path, b"{\"v\":2,\"ok\":true}").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"{\"v\":2,\"ok\":true}");
        // No leftover temp files in directory
        let leftovers: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "leftover tmp files: {leftovers:?}");
        let _ = fs::remove_dir_all(&dir);
    }
}
