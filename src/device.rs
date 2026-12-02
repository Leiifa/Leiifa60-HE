//! Raw HID transport to the MAD60 HE V2 configuration interface.
//!
//! The keyboard exposes a QMK/VIA-style 32-byte raw HID channel on usage page
//! 0xFF60 / usage 0x61. Every request is answered with a report that echoes the
//! request header, which is how replies are matched to requests (the keyboard
//! can also push unsolicited reports on the same endpoint).

use anyhow::{Context, Result, anyhow, bail};
use hidapi::{HidApi, HidDevice};
use std::time::{Duration, Instant};

pub const VID: u16 = 0x373B;
pub const PID: u16 = 0x1122;
const USAGE_PAGE: u16 = 0xFF60;
const USAGE: u16 = 0x61;
pub const REPORT_LEN: usize = 32;
const TIMEOUT: Duration = Duration::from_millis(1000);

pub type Report = [u8; REPORT_LEN];

pub struct Keyboard {
    dev: HidDevice,
    pub product: String,
}

impl Keyboard {
    pub fn open() -> Result<Self> {
        let api = HidApi::new().context("initialising HID")?;
        Self::open_with(&api)
    }

    pub fn open_with(api: &HidApi) -> Result<Self> {
        let info = api
            .device_list()
            .find(|d| {
                d.vendor_id() == VID
                    && d.product_id() == PID
                    && d.usage_page() == USAGE_PAGE
                    && d.usage() == USAGE
            })
            .ok_or_else(|| {
                anyhow!("MAD60 HE V2 not found (VID {VID:04X} PID {PID:04X}). Is it plugged in, and is the web driver tab closed?")
            })?;
        let product = info.product_string().unwrap_or("MAD60 HE V2").to_string();
        let dev = info.open_device(api).context("opening keyboard config interface")?;
        let mut kb = Self { dev, product };
        kb.drain();
        Ok(kb)
    }

    /// Discard any queued unsolicited reports.
    fn drain(&mut self) {
        let mut buf = [0u8; 64];
        for _ in 0..32 {
            match self.dev.read_timeout(&mut buf, 5) {
                Ok(n) if n > 0 => {}
                _ => break,
            }
        }
    }

    /// Send one 32-byte request and wait for the reply that echoes its header.
    pub fn xfer(&mut self, req: &[u8]) -> Result<Report> {
        if req.is_empty() {
            bail!("empty keyboard request");
        }
        crate::proto::check_raw_safety(req)?;
        if req.len() > REPORT_LEN {
            bail!("request longer than {REPORT_LEN} bytes");
        }
        let mut out = [0u8; REPORT_LEN + 1]; // leading byte = report ID 0
        out[1..=req.len()].copy_from_slice(req);
        self.dev.write(&out).context("writing to keyboard")?;

        // Requests on the vendor channel (byte 1 == 0x96) are matched on 3 bytes,
        // plain VIA requests on the command byte only.
        let header = if req.len() >= 3 && req[1] == crate::proto::CUSTOM_ID { 3 } else { 1 };
        let deadline = Instant::now() + TIMEOUT;
        let mut buf = [0u8; 64];
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                bail!("keyboard did not answer request {:02X?}", &req[..header]);
            }
            let wait_ms = left.as_millis().clamp(1, i32::MAX as u128) as i32;
            let n = self
                .dev
                .read_timeout(&mut buf, wait_ms)
                .context("reading from keyboard")?;
            if n == 0 {
                continue;
            }
            // Some backends keep the report-ID byte on reads; strip it.
            let data = if n == REPORT_LEN + 1 { &buf[1..n] } else { &buf[..n] };
            if data.len() < REPORT_LEN {
                continue;
            }
            if data[..header] == req[..header] {
                let mut r = [0u8; REPORT_LEN];
                r.copy_from_slice(&data[..REPORT_LEN]);
                return Ok(r);
            }
        }
    }
}
