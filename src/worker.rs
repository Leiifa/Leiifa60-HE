//! The keyboard thread, shared by both windows (egui `madctl-gui` and GPUI
//! `leiifa60-he`). No UI code in here.
//!
//! One thread owns the USB connection. The window hands it closures with
//! [`Worker::spawn`] and gets a [`Task`] back. Jobs run one at a time, in
//! order, so two pages can never interleave packets.
//!
//! The window is told when something changed through the `wake` callback given
//! to [`Worker::new`] (egui: request a repaint; GPUI: send on a channel the
//! window awaits). Nothing has to poll on a timer.
//!
//! Between jobs the thread:
//! * connects by itself when the keyboard is plugged in (every 2 s),
//! * checks the keyboard is still there (a firmware-version read every 2 s)
//!   and reports an unplug,
//! * reads live key depth while a page asks for it ([`Worker::set_live`]),
//!   keeping only the newest reading. Jobs always go first.
//!
//! The firmware gate stays inside each job: call `caps.require(..)` before any
//! write. `caps` already includes the user's "allow writes anyway" choice.

use crate::device::Keyboard;
use crate::features::firmware::{self, Capabilities};
use crate::iap::{self, UsbMode};
use crate::libhmk::{LibhmkDevice, NUM_KEYS};
use crate::proto::{self, LiveKey};
use anyhow::Result;
use hidapi::HidApi;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How often to look for the keyboard when it isn't connected, and how often
/// to check it's still there when nothing else is happening.
const IDLE_CHECK: Duration = Duration::from_secs(2);
/// Pause between stock live-depth reads when not calibrating.
const LIVE_GAP: Duration = Duration::from_millis(25);

/// What the window shows about the connection.
#[derive(Clone, Debug)]
pub struct ConnInfo {
    pub connected: bool,
    pub product: String,
    pub he_version: String,
    pub caps: Capabilities,
    /// Last connection error.
    pub error: Option<String>,
    /// User ticked "allow writes anyway" for firmware madctl hasn't checked.
    pub override_unverified: bool,
    /// Goes up by one every time the keyboard connects, so a window can tell
    /// "plugged in again" from "still connected" and read everything again.
    pub session: u64,
    /// Detected USB mode (Stock HE 1.01, Custom libhmk 373B:1123, DuckBread IAP 373B:210D, etc.).
    pub usb_mode: UsbMode,
}

impl ConnInfo {
    fn new() -> Self {
        Self {
            connected: false,
            product: String::new(),
            he_version: String::new(),
            caps: firmware::UNKNOWN,
            error: None,
            override_unverified: false,
            session: 0,
            usb_mode: UsbMode::Disconnected,
        }
    }

    /// True when the firmware version is one madctl hasn't checked.
    pub fn unverified(&self) -> bool {
        self.connected && self.caps.verified_on == "unknown"
    }

    /// Capabilities with the user's override applied.
    pub fn effective_caps(&self) -> Capabilities {
        if self.override_unverified && self.caps.verified_on == "unknown" {
            firmware::FIRMWARE_1_01
        } else {
            self.caps
        }
    }
}

type Job = Box<dyn FnOnce(&mut WorkerState, &Shared) + Send>;
type Wake = Arc<dyn Fn() + Send + Sync>;

enum Msg {
    Job(Job),
    WakeLive,
}

struct WorkerState {
    kb: Option<Keyboard>,
    hmk: Option<LibhmkDevice>,
    hid: Option<HidApi>,
    usb_mode: UsbMode,
    hmk_hd_analog: Option<bool>,
    last_hmk_dist: Option<[u8; NUM_KEYS]>,
    last_hmk_dist_um: Option<[u16; NUM_KEYS]>,
    last_stock_raw: Option<[u16; proto::KEYS]>,
    last_check: Instant,
    hmk_retry_at: Instant,
    stock_live_retry_at: Instant,
}

impl WorkerState {
    fn new() -> Self {
        let now = Instant::now();
        Self {
            kb: None,
            hmk: None,
            hid: HidApi::new().ok(),
            usb_mode: UsbMode::Disconnected,
            hmk_hd_analog: None,
            last_hmk_dist: None,
            last_hmk_dist_um: None,
            last_stock_raw: None,
            last_check: now,
            hmk_retry_at: now,
            stock_live_retry_at: now,
        }
    }

    fn detect_mode(&mut self) -> UsbMode {
        if self.hid.is_none() {
            self.hid = HidApi::new().ok();
        }
        match self.hid.as_mut() {
            Some(api) => iap::detect_usb_mode_with(api),
            None => UsbMode::Disconnected,
        }
    }

    fn open_stock_kb(&mut self) -> Result<Keyboard> {
        if let Some(api) = self.hid.as_ref() {
            Keyboard::open_with(api)
        } else {
            Keyboard::open()
        }
    }

    fn ensure_hmk(&mut self) -> Result<&mut LibhmkDevice> {
        if self.hmk.is_none() {
            if self.hid.is_none() {
                self.hid = HidApi::new().ok();
            }
            let dev = if let Some(api) = self.hid.as_mut() {
                let _ = api.refresh_devices();
                LibhmkDevice::open_with(api)?
            } else {
                LibhmkDevice::open()?
            };
            self.hmk = Some(dev);
            self.hmk_hd_analog = None;
        }
        Ok(self.hmk.as_mut().expect("opened"))
    }

    fn clear_live_cache(&mut self) {
        self.last_hmk_dist = None;
        self.last_hmk_dist_um = None;
        self.last_stock_raw = None;
    }

    fn clear_live(&mut self, sh: &Shared) {
        self.clear_live_cache();
        *sh.live.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    /// Handle a libhmk I/O error: drop handle/live cache, back off retry, and refresh `usb_mode`.
    /// When `only_on_mode_change` is true, only updates `sh.conn` and returns `true` if USB mode left `CustomLibhmk`.
    fn handle_hmk_err(&mut self, sh: &Shared, retry_ms: u64, only_on_mode_change: bool) -> bool {
        self.hmk = None;
        self.hmk_hd_analog = None;
        let now = Instant::now();
        self.hmk_retry_at = now + Duration::from_millis(retry_ms);
        let mode = self.detect_mode();
        if only_on_mode_change && mode == UsbMode::CustomLibhmk {
            self.clear_live_cache();
            return false;
        }
        self.usb_mode = mode;
        self.last_check = now;
        self.clear_live(sh);
        let mut c = sh.conn.lock().unwrap_or_else(|e| e.into_inner());
        c.connected = false;
        c.usb_mode = mode;
        true
    }
}

struct Shared {
    conn: Mutex<ConnInfo>,
    want_live: AtomicBool,
    /// Pause between live reads, in ms (25 normally, 150 while calibrating like the web app).
    live_gap_ms: AtomicU64,
    /// Newest live reading and when it was taken. Taken (not copied) by the window.
    live: Mutex<Option<(Vec<LiveKey>, Instant)>>,
    wake: Wake,
}

pub struct Worker {
    tx: Sender<Msg>,
    shared: Arc<Shared>,
}

/// A result that will arrive later. The window checks it when woken.
pub struct Task<T> {
    rx: Receiver<Result<T, String>>,
    done: Option<Result<T, String>>,
}

impl<T> Task<T> {
    /// `Some` once the job has finished (and from then on).
    pub fn poll(&mut self) -> Option<&Result<T, String>> {
        if self.done.is_none() {
            match self.rx.try_recv() {
                Ok(r) => self.done = Some(r),
                Err(TryRecvError::Disconnected) => self.done = Some(Err("keyboard thread stopped".into())),
                Err(TryRecvError::Empty) => {}
            }
        }
        self.done.as_ref()
    }

    /// Take the finished result out, leaving the task spent.
    pub fn take(&mut self) -> Option<Result<T, String>> {
        self.poll();
        self.done.take()
    }
}

/// USB errors mean the keyboard is gone; the thread reconnects later.
fn is_connection_error(msg: &str) -> bool {
    msg.contains("reading from keyboard") || msg.contains("writing to keyboard") || msg.contains("did not answer")
}

fn mark_lost(st: &mut WorkerState, sh: &Shared, msg: String) {
    st.kb = None;
    st.clear_live(sh);
    let mode = st.detect_mode();
    st.usb_mode = mode;
    let mut c = sh.conn.lock().unwrap_or_else(|e| e.into_inner());
    c.connected = false;
    c.usb_mode = mode;
    c.error = Some(msg);
}

fn try_connect_changed(st: &mut WorkerState, sh: &Shared) -> bool {
    match connect(st, sh) {
        Ok(changed) => changed,
        Err(msg) => !msg.is_empty(),
    }
}

/// Open the stock HE 1.01 keyboard if present (or detect Custom libhmk / bootloader).
/// Returns whether the connection state changed.
fn connect(st: &mut WorkerState, sh: &Shared) -> Result<bool, String> {
    if st.kb.is_some() {
        return Ok(false);
    }
    let prev_mode = st.usb_mode;
    let mode = st.detect_mode();
    st.usb_mode = mode;
    if mode != UsbMode::StockHe101 {
        if mode != UsbMode::CustomLibhmk {
            st.hmk = None;
            st.hmk_hd_analog = None;
        }
        let mut c = sh.conn.lock().unwrap_or_else(|e| e.into_inner());
        let next_err = if mode == UsbMode::Disconnected {
            Some("MAD60 HE V2 not found".to_string())
        } else {
            None
        };
        let changed = c.connected || c.usb_mode != mode || c.error != next_err;
        c.connected = false;
        c.usb_mode = mode;
        c.error = next_err;
        if mode == UsbMode::CustomLibhmk {
            c.product = "MAD60 HE V2 (libhmk)".to_string();
            if prev_mode != UsbMode::CustomLibhmk {
                c.session += 1;
            }
        }
        return if changed {
            Err(c.error.clone().unwrap_or_else(|| mode.label().to_string()))
        } else {
            Err(String::new())
        };
    }
    st.hmk = None;
    st.hmk_hd_analog = None;
    let opened = st.open_stock_kb().and_then(|mut kb| {
        let he = proto::he_version(&mut kb)?;
        Ok((kb, he))
    });
    match opened {
        Ok((kb, he)) => {
            let mut c = sh.conn.lock().unwrap_or_else(|e| e.into_inner());
            c.connected = true;
            c.product = kb.product.clone();
            c.caps = firmware::capabilities(&he);
            c.he_version = he;
            c.error = None;
            c.session += 1;
            c.usb_mode = UsbMode::StockHe101;
            st.kb = Some(kb);
            st.usb_mode = UsbMode::StockHe101;
            Ok(true)
        }
        Err(e) => {
            let mode = st.detect_mode();
            st.usb_mode = mode;
            let msg = format!("{e:#}");
            let mut c = sh.conn.lock().unwrap_or_else(|e| e.into_inner());
            let changed = c.connected || c.usb_mode != mode || c.error.as_deref() != Some(msg.as_str());
            c.connected = false;
            c.usb_mode = mode;
            c.error = Some(msg.clone());
            if changed { Err(msg) } else { Err(String::new()) }
        }
    }
}

/// Work done when no job came in for a while. Returns true if the window should hear about it.
fn idle(st: &mut WorkerState, sh: &Shared) -> bool {
    if st.kb.is_none() {
        if st.usb_mode == UsbMode::CustomLibhmk && sh.want_live.load(Ordering::Relaxed) {
            if st.hmk.is_none() && Instant::now() >= st.hmk_retry_at && st.ensure_hmk().is_err() {
                return st.handle_hmk_err(sh, 1000, true);
            }
            if let Some(dev) = st.hmk.as_ref() {
                // Auto-probe v2.15+ 0xF3 1 µm live analog telemetry once per session; fall back transparently to 0x05.
                if st.hmk_hd_analog != Some(false) {
                    match dev.analog_info_hd_array() {
                        Ok(Some(samples)) => {
                            st.hmk_hd_analog = Some(true);
                            st.last_check = Instant::now();
                            let dists_um: [u16; NUM_KEYS] = std::array::from_fn(|i| samples[i].1);
                            if st.last_hmk_dist_um == Some(dists_um) {
                                return false;
                            }
                            st.last_hmk_dist_um = Some(dists_um);
                            let mut out = vec![LiveKey { adc: 0, depth: 0.0, status: 0 }; proto::KEYS];
                            for (led_idx, pk) in crate::features::keymap::LAYOUT.iter().enumerate() {
                                if let Some(&(adc, dist_um)) = samples.get(led_idx) {
                                    let m_idx = proto::key_index(pk.row as usize, pk.col as usize);
                                    if m_idx < out.len() {
                                        let depth_mm = dist_um as f32 / 1000.0;
                                        let status_u8 = ((dist_um as u32 * 255 + 2000) / 4000).min(255) as u8;
                                        out[m_idx] = LiveKey { adc, depth: depth_mm, status: status_u8 };
                                    }
                                }
                            }
                            *sh.live.lock().unwrap_or_else(|e| e.into_inner()) = Some((out, Instant::now()));
                            return true;
                        }
                        Ok(None) => {
                            st.hmk_hd_analog = Some(false);
                        }
                        Err(_) => return st.handle_hmk_err(sh, 500, true),
                    }
                }
                match dev.analog_info_array() {
                    Ok(samples) => {
                        st.last_check = Instant::now();
                        let dists: [u8; NUM_KEYS] = std::array::from_fn(|i| samples[i].1);
                        if st.last_hmk_dist == Some(dists) {
                            return false;
                        }
                        st.last_hmk_dist = Some(dists);
                        let mut out = vec![LiveKey { adc: 0, depth: 0.0, status: 0 }; proto::KEYS];
                        for (led_idx, pk) in crate::features::keymap::LAYOUT.iter().enumerate() {
                            if let Some(&(adc, dist)) = samples.get(led_idx) {
                                let m_idx = proto::key_index(pk.row as usize, pk.col as usize);
                                if m_idx < out.len() {
                                    out[m_idx] = LiveKey { adc, depth: crate::libhmk::dist_to_mm(dist), status: dist };
                                }
                            }
                        }
                        *sh.live.lock().unwrap_or_else(|e| e.into_inner()) = Some((out, Instant::now()));
                        return true;
                    }
                    Err(_) => return st.handle_hmk_err(sh, 500, true),
                }
            }
        } else {
            st.clear_live_cache();
            if st.usb_mode == UsbMode::CustomLibhmk && st.last_check.elapsed() >= IDLE_CHECK {
                st.last_check = Instant::now();
                // Keepalive ping on the warm libhmk handle avoids Windows SetupAPI scans while idle.
                if let Some(dev) = st.hmk.as_ref() {
                    if dev.firmware_version().is_ok() {
                        return false;
                    }
                    st.hmk = None;
                    st.hmk_hd_analog = None;
                }
                return try_connect_changed(st, sh);
            }
        }
        if st.last_check.elapsed() < IDLE_CHECK {
            return false;
        }
        st.last_check = Instant::now();
        return try_connect_changed(st, sh);
    }
    st.hmk = None;
    if sh.want_live.load(Ordering::Relaxed) {
        let now = Instant::now();
        if now < st.stock_live_retry_at {
            return false;
        }
        st.last_check = now;
        let kb = st.kb.as_mut().expect("connected");
        match proto::live(kb) {
            Ok(v) => {
                let mut raw = [0u16; proto::KEYS];
                for (slot, k) in raw.iter_mut().zip(&v) {
                    *slot = proto::mm_to_raw(k.depth);
                }
                if st.last_stock_raw == Some(raw) {
                    return false;
                }
                st.last_stock_raw = Some(raw);
                *sh.live.lock().unwrap_or_else(|e| e.into_inner()) = Some((v, Instant::now()));
                true
            }
            Err(e) => {
                let msg = format!("{e:#}");
                if is_connection_error(&msg) {
                    mark_lost(st, sh, msg);
                    true
                } else {
                    st.stock_live_retry_at = Instant::now() + Duration::from_millis(250);
                    false
                }
            }
        }
    } else if st.last_check.elapsed() >= IDLE_CHECK {
        st.last_check = Instant::now();
        let kb = st.kb.as_mut().expect("connected");
        match proto::he_version(kb) {
            Ok(_) => false,
            Err(e) => {
                mark_lost(st, sh, format!("{e:#}"));
                true
            }
        }
    } else {
        false
    }
}

impl Worker {
    /// Start the keyboard thread. `wake` is called (from that thread) whenever
    /// a job finished, the connection changed, or a new live reading arrived.
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Self {
        let shared = Arc::new(Shared {
            conn: Mutex::new(ConnInfo::new()),
            want_live: AtomicBool::new(false),
            live_gap_ms: AtomicU64::new(LIVE_GAP.as_millis() as u64),
            live: Mutex::new(None),
            wake: Arc::new(wake),
        });
        let (tx, rx) = channel::<Msg>();
        let sh = shared.clone();
        std::thread::Builder::new()
            .name("keyboard".into())
            .spawn(move || {
                let mut st = WorkerState::new();
                let _ = connect(&mut st, &sh);
                (sh.wake)();
                st.last_check = Instant::now();
                loop {
                    let want_live = sh.want_live.load(Ordering::Relaxed);
                    let hmk_active = st.kb.is_none()
                        && want_live
                        && st.usb_mode == UsbMode::CustomLibhmk
                        && (st.hmk.is_some() || Instant::now() >= st.hmk_retry_at);
                    let wait = if st.kb.is_some() && want_live {
                        if Instant::now() < st.stock_live_retry_at {
                            Duration::from_millis(100)
                        } else {
                            Duration::from_millis(sh.live_gap_ms.load(Ordering::Relaxed))
                        }
                    } else if hmk_active {
                        Duration::from_millis(sh.live_gap_ms.load(Ordering::Relaxed).max(16))
                    } else {
                        IDLE_CHECK
                    };
                    match rx.recv_timeout(wait) {
                        Ok(Msg::Job(job)) => {
                            job(&mut st, &sh);
                            (sh.wake)();
                        }
                        Ok(Msg::WakeLive) => {
                            st.clear_live_cache();
                            if sh.want_live.load(Ordering::Relaxed) && idle(&mut st, &sh) {
                                (sh.wake)();
                            }
                        }
                        Err(RecvTimeoutError::Timeout) => {
                            if idle(&mut st, &sh) {
                                (sh.wake)();
                            }
                        }
                        Err(RecvTimeoutError::Disconnected) => break, // window closed
                    }
                }
            })
            .expect("spawn keyboard thread");
        Self { tx, shared }
    }

    /// Current connection info (cheap clone).
    pub fn info(&self) -> ConnInfo {
        self.shared.conn.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The "allow writes anyway" choice for firmware madctl hasn't checked.
    pub fn set_override_unverified(&self, on: bool) {
        self.shared.conn.lock().unwrap_or_else(|e| e.into_inner()).override_unverified = on;
        (self.shared.wake)();
    }

    /// Turn live key-depth reading on or off (only while a page shows it).
    pub fn set_live(&self, on: bool) {
        let prev = self.shared.want_live.swap(on, Ordering::Relaxed);
        if !on {
            *self.shared.live.lock().unwrap_or_else(|e| e.into_inner()) = None;
        } else if !prev {
            let _ = self.tx.send(Msg::WakeLive);
        }
    }

    /// Slow live reading down (`Some(gap)`, e.g. 150 ms while calibrating, as
    /// the web app does) or back to full speed (`None`).
    pub fn set_live_gap(&self, gap: Option<Duration>) {
        self.shared.live_gap_ms.store(gap.unwrap_or(LIVE_GAP).as_millis().max(1) as u64, Ordering::Relaxed);
    }

    /// The newest live reading since the last call, if any.
    pub fn take_live(&self) -> Option<Vec<LiveKey>> {
        self.shared.live.lock().unwrap_or_else(|e| e.into_inner()).take().map(|(v, _)| v)
    }

    fn enqueue<T: Send + 'static>(&self, f: impl FnOnce(&mut WorkerState, &Shared) -> Result<T, String> + Send + 'static) -> Task<T> {
        let (rtx, rrx) = channel();
        let _ = self.tx.send(Msg::Job(Box::new(move |st, sh| {
            let _ = rtx.send(f(st, sh));
        })));
        Task { rx: rrx, done: None }
    }

    /// Run `f` on the keyboard thread. `caps` already has the user's override
    /// applied; call `caps.require(..)` before any write.
    pub fn spawn<T, F>(&self, f: F) -> Task<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Keyboard, &Capabilities) -> Result<T> + Send + 'static,
    {
        self.enqueue(move |st, sh| {
            st.hmk = None;
            if let Err(e) = connect(st, sh) {
                let why = if e.is_empty() { sh.conn.lock().unwrap_or_else(|e| e.into_inner()).error.clone().unwrap_or_default() } else { e };
                return Err(format!("keyboard not connected: {why}"));
            }
            let caps = sh.conn.lock().unwrap_or_else(|e| e.into_inner()).effective_caps();
            let r = f(st.kb.as_mut().expect("connected"), &caps).map_err(|e| format!("{e:#}"));
            if let Err(msg) = &r
                && is_connection_error(msg)
            {
                mark_lost(st, sh, msg.clone());
            }
            r
        })
    }

    /// Drop the connection and open it again.
    pub fn reconnect(&self) -> Task<()> {
        self.enqueue(move |st, sh| {
            st.kb = None;
            st.hmk = None;
            st.clear_live(sh);
            // Force prev_mode reset so CustomLibhmk reconnect bumps session too.
            st.usb_mode = UsbMode::Disconnected;
            match connect(st, sh) {
                Ok(_) => Ok(()),
                Err(_) if st.usb_mode == UsbMode::CustomLibhmk => Ok(()),
                Err(e) if e.is_empty() => Err(sh.conn.lock().unwrap_or_else(|e| e.into_inner()).error.clone().unwrap_or_default()),
                Err(e) => Err(e),
            }
        })
    }

    /// Run a custom `libhmk` Raw HID job on the serialized keyboard thread,
    /// reusing the persistent `LibhmkDevice` handle across commands and live reads.
    pub fn spawn_libhmk_dev<T, F>(&self, f: F) -> Task<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut LibhmkDevice) -> Result<T> + Send + 'static,
    {
        self.enqueue(move |st, sh| {
            st.kb = None;
            let r = st.ensure_hmk().and_then(f).map_err(|e| format!("{e:#}"));
            if r.is_err() {
                st.handle_hmk_err(sh, 500, false);
            }
            r
        })
    }

    /// Run a custom `libhmk` Raw HID job on the serialized keyboard thread.
    /// Avoids a redundant USB HID re-enumeration on success, while refreshing
    /// `usb_mode` immediately if the command fails (e.g. keyboard unplugged).
    pub fn spawn_libhmk<T, F>(&self, f: F) -> Task<T>
    where
        T: Send + 'static,
        F: FnOnce() -> Result<T> + Send + 'static,
    {
        self.enqueue(move |st, sh| {
            // Release cached libhmk handle before a self-opening job runs.
            st.hmk = None;
            let r = f().map_err(|e| format!("{e:#}"));
            if r.is_err() && st.kb.is_none() {
                st.handle_hmk_err(sh, 500, false);
            }
            r
        })
    }

    /// Run a raw USB job (such as DuckBread IAP firmware switching) on the serialized
    /// keyboard thread without requiring a stock HE 1.01 handle. Passes the open stock
    /// `Option<Keyboard>` so callers can optionally back up settings before dropping it
    /// and flashing, plus a `notify` callback to wake the UI on progress updates.
    pub fn spawn_raw<T, F>(&self, f: F) -> Task<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Option<Keyboard>, &dyn Fn()) -> Result<T> + Send + 'static,
    {
        self.enqueue(move |st, sh| {
            st.hmk = None;
            st.clear_live_cache();
            let prev_mode = st.usb_mode;
            let wake_ref = sh.wake.as_ref();
            let r = f(&mut st.kb, &move || (wake_ref)()).map_err(|e| format!("{e:#}"));
            // Refresh USB mode snapshot after raw USB operation
            let mode = if st.kb.is_some() { UsbMode::StockHe101 } else { st.detect_mode() };
            st.usb_mode = mode;
            let mut c = sh.conn.lock().unwrap_or_else(|e| e.into_inner());
            c.usb_mode = mode;
            if st.kb.is_none() {
                c.connected = false;
            }
            if mode == UsbMode::CustomLibhmk && prev_mode != UsbMode::CustomLibhmk {
                c.product = "MAD60 HE V2 (libhmk)".to_string();
                c.session += 1;
            }
            r
        })
    }
}
