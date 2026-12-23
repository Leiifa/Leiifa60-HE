//! OBS telemetry overlay server (`madctl overlay`).
//!
//! Captures keystrokes passively via a hidden Windows Raw Input
//! (`HWND_MESSAGE` + `RIDEV_INPUTSINK`) listener timestamped with
//! `QueryPerformanceCounter` (microseconds). By default, also runs a light 4 Hz
//! read-only HID sensor readout probe on the separate config interface to display
//! board readout latency and auto-detect firmware; pass `--no-probe` for pure
//! passive keystroke mode with zero HID traffic.

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

const OVERLAY_HTML: &str = include_str!("overlay.html");
const CONFIG_HTML: &str = include_str!("overlay_config.html");
const CONFIG_PLACEHOLDER: &str = "__OVERLAY_CONFIG_JSON__";
const MAX_CONNECTIONS: usize = 48;
const MAX_HEADER_BYTES: usize = 8192;
const MAX_BODY_BYTES: usize = 64 * 1024;

fn default_scale() -> String {
    "1.0".to_string()
}

fn default_probe() -> bool {
    true
}

/// Live overlay configuration shared between the HTTP routes and SSE stream.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverlayConfig {
    pub label: String,
    pub keys: String,
    pub layout: String,
    pub theme: String,
    #[serde(default = "default_scale")]
    pub scale: String,
    #[serde(default = "default_probe")]
    pub probe: bool,
}

#[derive(Debug, Deserialize)]
struct ConfigPatch {
    label: Option<String>,
    keys: Option<String>,
    layout: Option<String>,
    theme: Option<String>,
    scale: Option<String>,
    probe: Option<bool>,
}

impl Default for OverlayConfig {
    fn default() -> Self {
        Self {
            label: "LeiifaMLv2".to_string(),
            keys: "B,C".to_string(),
            layout: "compact".to_string(),
            theme: "leiifa".to_string(),
            scale: default_scale(),
            probe: default_probe(),
        }
    }
}

impl OverlayConfig {
    pub fn normalized(self) -> Self {
        let label = self.label.trim().to_string();
        let label = if label.is_empty() { "LeiifaMLv2".to_string() } else { label };

        let keys: Vec<&str> = self
            .keys
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        let keys = if keys.is_empty() { "B,C".to_string() } else { keys.join(",") };

        let layout = match self.layout.trim().to_ascii_lowercase().as_str() {
            "full" => "full".to_string(),
            _ => "compact".to_string(),
        };

        let theme = match self.theme.trim().to_ascii_lowercase().as_str() {
            "stock" => "stock".to_string(),
            _ => "leiifa".to_string(),
        };

        let scale = match self.scale.trim() {
            "1.25" => "1.25".to_string(),
            "1.5" => "1.5".to_string(),
            _ => "1.0".to_string(),
        };

        Self { label, keys, layout, theme, scale, probe: self.probe }
    }

    fn apply_patch(&mut self, patch: ConfigPatch) {
        if let Some(label) = patch.label {
            self.label = label;
        }
        if let Some(keys) = patch.keys {
            self.keys = keys;
        }
        if let Some(layout) = patch.layout {
            self.layout = layout;
        }
        if let Some(theme) = patch.theme {
            self.theme = theme;
        }
        if let Some(scale) = patch.scale {
            self.scale = scale;
        }
        if let Some(probe) = patch.probe {
            self.probe = probe;
        }
        *self = self.clone().normalized();
    }

    fn to_safe_inline_json(&self) -> String {
        let json = serde_json::to_string(self).unwrap_or_else(|_| "{}".to_string());
        // Prevent user input from closing <script>, opening HTML comments (<!--), or injecting entities.
        json.replace('<', "\\u003c")
            .replace('>', "\\u003e")
            .replace('&', "\\u0026")
    }

    fn to_sse_event(&self) -> String {
        let cfg_json = serde_json::to_string(self).unwrap_or_else(|_| "{}".to_string());
        format!("{{\"config\":{cfg_json}}}")
    }
}

#[derive(Clone, Default)]
struct Broadcaster {
    clients: Arc<Mutex<Vec<SyncSender<String>>>>,
}

impl Broadcaster {
    fn subscribe(&self) -> mpsc::Receiver<String> {
        let (tx, rx) = mpsc::sync_channel(512);
        if let Ok(mut clients) = self.clients.lock() {
            clients.push(tx);
        }
        rx
    }

    fn send_json(&self, payload: &str) {
        let msg = format!("data: {payload}\n\n");
        if let Ok(mut clients) = self.clients.lock() {
            clients.retain(|tx| match tx.try_send(msg.clone()) {
                Ok(()) => true,
                Err(TrySendError::Full(_)) => true,
                Err(TrySendError::Disconnected(_)) => false,
            });
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum RawInputMsg {
    Key {
        key_id: &'static str,
        down: bool,
        ts_us: u64,
    },
    Reset {
        ts_us: u64,
    },
}

struct SharedState {
    port: u16,
    config: Mutex<OverlayConfig>,
    broadcaster: Broadcaster,
    probe_enabled: Arc<AtomicBool>,
    user_set_label: AtomicBool,
    user_set_theme: AtomicBool,
    dispatch_tx: SyncSender<RawInputMsg>,
}

struct ConnGuard(Arc<AtomicUsize>);

impl Drop for ConnGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

fn try_acquire_conn(counter: &Arc<AtomicUsize>) -> Option<ConnGuard> {
    let mut cur = counter.load(Ordering::Acquire);
    loop {
        if cur >= MAX_CONNECTIONS {
            return None;
        }
        match counter.compare_exchange_weak(cur, cur + 1, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) => return Some(ConnGuard(Arc::clone(counter))),
            Err(actual) => cur = actual,
        }
    }
}

fn is_allowed_origin(origin: Option<&str>, port: u16) -> bool {
    let Some(orig) = origin else {
        return true;
    };
    let expected_ip = format!("http://127.0.0.1:{port}");
    let expected_host = format!("http://localhost:{port}");
    orig.eq_ignore_ascii_case(&expected_ip) || orig.eq_ignore_ascii_case(&expected_host)
}

#[cfg(windows)]
fn open_local_config_url(port: u16, url: &str) -> Result<()> {
    let expected = format!("http://127.0.0.1:{port}/config");
    if url != expected || url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        bail!("refused to open unexpected overlay URL");
    }
    win32_raw::shell_open_url(url)
}

fn spawn_key_dispatcher(broadcaster: Broadcaster) -> Result<SyncSender<RawInputMsg>> {
    let (tx, rx) = mpsc::sync_channel::<RawInputMsg>(1024);
    thread::Builder::new()
        .name("madctl-key-dispatch".into())
        .spawn(move || {
            let mut pressed: HashSet<&'static str> = HashSet::with_capacity(32);
            while let Ok(msg) = rx.recv() {
                match msg {
                    RawInputMsg::Key { key_id, down, ts_us } => {
                        if down {
                            // Filter Windows OS auto-repeat on held keys.
                            if !pressed.insert(key_id) {
                                continue;
                            }
                            if key_id == "F9" {
                                // Clear any stuck keys while keeping F9 pressed until its break event.
                                pressed.clear();
                                pressed.insert("F9");
                                let payload = format!("{{\"reset\":true,\"ts_us\":{ts_us}}}");
                                broadcaster.send_json(&payload);
                                continue;
                            }
                            broadcaster.send_json(&format_key_event(key_id, true, ts_us));
                        } else {
                            if !pressed.remove(key_id) {
                                continue;
                            }
                            if key_id == "F9" {
                                continue;
                            }
                            broadcaster.send_json(&format_key_event(key_id, false, ts_us));
                        }
                    }
                    RawInputMsg::Reset { ts_us } => {
                        pressed.clear();
                        let payload = format!("{{\"reset\":true,\"ts_us\":{ts_us}}}");
                        broadcaster.send_json(&payload);
                    }
                }
            }
        })?;
    Ok(tx)
}

/// Entry point for `madctl overlay`.
pub fn run(
    port: u16,
    config: OverlayConfig,
    no_open: bool,
    user_set_label: bool,
    user_set_theme: bool,
) -> Result<()> {
    #[cfg(not(windows))]
    {
        let _ = (port, config, no_open, user_set_label, user_set_theme);
        bail!("`madctl overlay` is Windows-only (requires Win32 Raw Input)");
    }

    #[cfg(windows)]
    {
        let config = config.normalized();
        let probe_on = config.probe;
        let addr = format!("127.0.0.1:{port}");
        let listener = TcpListener::bind(&addr)
            .with_context(|| format!("failed to bind overlay server on http://{addr}"))?;

        let broadcaster = Broadcaster::default();
        let dispatch_tx = spawn_key_dispatcher(broadcaster.clone())
            .context("failed to start overlay key dispatcher thread")?;

        let probe_enabled = Arc::new(AtomicBool::new(probe_on));
        let state = Arc::new(SharedState {
            port,
            config: Mutex::new(config),
            broadcaster,
            probe_enabled: probe_enabled.clone(),
            user_set_label: AtomicBool::new(user_set_label),
            user_set_theme: AtomicBool::new(user_set_theme),
            dispatch_tx: dispatch_tx.clone(),
        });

        // Start passive Win32 Raw Input listener before serving.
        win32_raw::spawn_listener(dispatch_tx)
            .context("failed to initialize Win32 Raw Input listener")?;

        // Start light 4 Hz (250 ms) read-only full 61-key Hall sensor readout probe
        // on the separate config interface (auto-detects LeiifaMLv2 or Stock 1.01;
        // releases USB handle immediately when paused in /config).
        spawn_sensor_probe(state.clone());

        let obs_url = format!("http://127.0.0.1:{port}/");
        let cfg_url = format!("http://127.0.0.1:{port}/config");
        println!("OBS Browser Source: {obs_url}");
        println!("Config GUI: {cfg_url}");
        println!("Press F9 anywhere to reset stats, or Ctrl+C to stop.");

        if !no_open
            && let Err(err) = open_local_config_url(port, &cfg_url)
        {
            eprintln!("warning: failed to open browser automatically: {err}");
        }

        let active_conns = Arc::new(AtomicUsize::new(0));
        for incoming in listener.incoming() {
            match incoming {
                Ok(mut stream) => {
                    let Some(guard) = try_acquire_conn(&active_conns) else {
                        let _ = stream.set_write_timeout(Some(Duration::from_millis(250)));
                        let _ = write_response(
                            &mut stream,
                            "503 Service Unavailable",
                            "text/plain; charset=utf-8",
                            b"Service Unavailable",
                        );
                        continue;
                    };
                    let st = state.clone();
                    thread::spawn(move || {
                        let _guard = guard;
                        let _ = handle_connection(stream, st);
                    });
                }
                Err(err) => {
                    eprintln!("warning: accept failed: {err}");
                }
            }
        }
        Ok(())
    }
}

// ------------------------------------------------------------------ HTTP / SSE

struct HttpRequest {
    method: String,
    path: String,
    origin: Option<String>,
    body: Vec<u8>,
}

enum ParseError {
    HeadersTooLarge,
    PayloadTooLarge,
    BadRequest(&'static str),
    Io(std::io::Error),
}

impl From<std::io::Error> for ParseError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

fn read_line_limited<R: BufRead>(
    reader: &mut R,
    out: &mut String,
    max_bytes: usize,
) -> std::result::Result<usize, ParseError> {
    out.clear();
    let mut limited = reader.take(max_bytes as u64 + 1);
    let n = limited.read_line(out)?;
    if n > max_bytes {
        return Err(ParseError::HeadersTooLarge);
    }
    Ok(n)
}

fn parse_http_request_from<R: BufRead>(
    reader: &mut R,
) -> std::result::Result<Option<HttpRequest>, ParseError> {
    let mut remaining = MAX_HEADER_BYTES;
    let mut request_line = String::new();
    let n = read_line_limited(reader, &mut request_line, remaining)?;
    if n == 0 {
        return Ok(None);
    }
    if !request_line.ends_with('\n') {
        return Err(ParseError::HeadersTooLarge);
    }
    remaining = remaining.saturating_sub(n);

    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let raw_target = parts.next().unwrap_or("/");
    if method.is_empty() {
        return Err(ParseError::BadRequest("missing HTTP method"));
    }
    let path = raw_target.split('?').next().unwrap_or("/").to_string();

    let mut headers = HashMap::new();
    let mut header_count = 0usize;
    let mut line = String::new();
    loop {
        if remaining == 0 {
            return Err(ParseError::HeadersTooLarge);
        }
        let read = read_line_limited(reader, &mut line, remaining)?;
        if read == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if !line.ends_with('\n') {
            return Err(ParseError::HeadersTooLarge);
        }
        remaining = remaining.saturating_sub(read);
        header_count += 1;
        if header_count > 128 {
            return Err(ParseError::HeadersTooLarge);
        }
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }

    let content_length: usize = match headers.get("content-length") {
        Some(v) => v
            .parse::<usize>()
            .map_err(|_| ParseError::BadRequest("invalid Content-Length"))?,
        None => 0,
    };
    if content_length > MAX_BODY_BYTES {
        return Err(ParseError::PayloadTooLarge);
    }

    let mut body = vec![0u8; content_length];
    if content_length > 0 {
        reader.read_exact(&mut body)?;
    }

    let origin = headers.remove("origin");
    Ok(Some(HttpRequest { method, path, origin, body }))
}

fn parse_http_request(stream: &mut TcpStream) -> std::result::Result<Option<HttpRequest>, ParseError> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut reader = BufReader::new(stream);
    parse_http_request_from(&mut reader)
}

fn write_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
) -> std::io::Result<()> {
    let header = format!(
        "HTTP/1.1 {status}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Cache-Control: no-cache, no-store\r\n\
         Connection: close\r\n\
         \r\n",
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

fn render_html(template: &str, config: &OverlayConfig) -> String {
    template.replace(CONFIG_PLACEHOLDER, &config.to_safe_inline_json())
}

fn handle_connection(mut stream: TcpStream, state: Arc<SharedState>) -> Result<()> {
    let req = match parse_http_request(&mut stream) {
        Ok(Some(req)) => req,
        Ok(None) => return Ok(()),
        Err(ParseError::HeadersTooLarge) => {
            let _ = write_response(
                &mut stream,
                "431 Request Header Fields Too Large",
                "text/plain; charset=utf-8",
                b"Request Header Fields Too Large",
            );
            return Ok(());
        }
        Err(ParseError::PayloadTooLarge) => {
            let _ = write_response(
                &mut stream,
                "413 Payload Too Large",
                "text/plain; charset=utf-8",
                b"Payload Too Large",
            );
            return Ok(());
        }
        Err(ParseError::BadRequest(msg)) => {
            let _ = write_response(&mut stream, "400 Bad Request", "text/plain; charset=utf-8", msg.as_bytes());
            return Ok(());
        }
        Err(ParseError::Io(e)) => return Err(e.into()),
    };

    if (req.path == "/events" || req.path.starts_with("/api/") || req.method == "OPTIONS")
        && !is_allowed_origin(req.origin.as_deref(), state.port)
    {
        let _ = write_response(&mut stream, "403 Forbidden", "text/plain; charset=utf-8", b"Forbidden");
        return Ok(());
    }

    match (req.method.as_str(), req.path.as_str()) {
        ("OPTIONS", _) => {
            let _ = write_response(&mut stream, "204 No Content", "text/plain; charset=utf-8", b"");
        }
        ("GET", "/") => {
            let cfg = state.config.lock().map_err(|_| anyhow::anyhow!("config lock poisoned"))?.clone();
            let html = render_html(OVERLAY_HTML, &cfg);
            let _ = write_response(&mut stream, "200 OK", "text/html; charset=utf-8", html.as_bytes());
        }
        ("GET", "/config") => {
            let cfg = state.config.lock().map_err(|_| anyhow::anyhow!("config lock poisoned"))?.clone();
            let html = render_html(CONFIG_HTML, &cfg);
            let _ = write_response(&mut stream, "200 OK", "text/html; charset=utf-8", html.as_bytes());
        }
        ("GET", "/events") => {
            serve_sse(stream, state)?;
        }
        ("POST", "/api/config") => {
            let patch: ConfigPatch = match serde_json::from_slice(&req.body) {
                Ok(p) => p,
                Err(err) => {
                    let msg = format!("{{\"error\":{}}}", serde_json::to_string(&err.to_string()).unwrap_or_else(|_| "\"invalid json\"".to_string()));
                    let _ = write_response(&mut stream, "400 Bad Request", "application/json", msg.as_bytes());
                    return Ok(());
                }
            };
            if patch.label.is_some() {
                state.user_set_label.store(true, Ordering::Relaxed);
            }
            if patch.theme.is_some() {
                state.user_set_theme.store(true, Ordering::Relaxed);
            }
            let updated = {
                let mut guard = state.config.lock().map_err(|_| anyhow::anyhow!("config lock poisoned"))?;
                guard.apply_patch(patch);
                guard.clone()
            };
            state.probe_enabled.store(updated.probe, Ordering::Relaxed);
            state.broadcaster.send_json(&updated.to_sse_event());
            let resp = serde_json::to_string(&updated).unwrap_or_else(|_| "{}".to_string());
            let _ = write_response(&mut stream, "200 OK", "application/json", resp.as_bytes());
        }
        ("POST", "/api/reset") => {
            let ts_us = current_ts_us();
            // Route through the key dispatcher so server-side `pressed` state is cleared atomically.
            if state.dispatch_tx.try_send(RawInputMsg::Reset { ts_us }).is_err() {
                let payload = format!("{{\"reset\":true,\"ts_us\":{ts_us}}}");
                state.broadcaster.send_json(&payload);
            }
            let _ = write_response(&mut stream, "200 OK", "application/json", b"{\"ok\":true}");
        }
        _ => {
            let _ = write_response(&mut stream, "404 Not Found", "text/plain; charset=utf-8", b"Not Found");
        }
    }

    Ok(())
}

fn serve_sse(mut stream: TcpStream, state: Arc<SharedState>) -> Result<()> {
    let _ = stream.set_read_timeout(None);
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_nodelay(true);

    let headers = "HTTP/1.1 200 OK\r\n\
                   Content-Type: text/event-stream; charset=utf-8\r\n\
                   Cache-Control: no-cache, no-store\r\n\
                   Connection: keep-alive\r\n\
                   X-Accel-Buffering: no\r\n\
                   \r\n";
    stream.write_all(headers.as_bytes())?;

    // Subscribe before reading snapshot so we never miss a live config broadcast.
    let rx = state.broadcaster.subscribe();
    let init_event = {
        let cfg = state.config.lock().map_err(|_| anyhow::anyhow!("config lock poisoned"))?.clone();
        format!("data: {}\n\n", cfg.to_sse_event())
    };
    stream.write_all(init_event.as_bytes())?;
    stream.flush()?;

    loop {
        match rx.recv_timeout(Duration::from_secs(15)) {
            Ok(msg) => {
                if stream.write_all(msg.as_bytes()).is_err() || stream.flush().is_err() {
                    break;
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if stream.write_all(b": keepalive\n\n").is_err() || stream.flush().is_err() {
                    break;
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ Scancodes

/// Map PS/2 Set 1 scancode + E0 extended flag to a standard 60% ANSI key name
/// (plus `F9` for global reset and arrow keys for 60% arrow-toggle layers).
pub fn map_scancode(make_code: u16, is_e0: bool) -> Option<&'static str> {
    if is_e0 {
        match make_code {
            0x1C => Some("NumEnter"),
            0x1D => Some("RCtrl"),
            0x38 => Some("RAlt"),
            0x48 => Some("Up"),
            0x4B => Some("Left"),
            0x4D => Some("Right"),
            0x50 => Some("Down"),
            0x5B => Some("LWin"),
            0x5C => Some("RWin"),
            0x5D => Some("Menu"),
            _ => None,
        }
    } else {
        match make_code {
            0x01 => Some("Esc"),
            0x02 => Some("1"),
            0x03 => Some("2"),
            0x04 => Some("3"),
            0x05 => Some("4"),
            0x06 => Some("5"),
            0x07 => Some("6"),
            0x08 => Some("7"),
            0x09 => Some("8"),
            0x0A => Some("9"),
            0x0B => Some("0"),
            0x0C => Some("-"),
            0x0D => Some("="),
            0x0E => Some("Backspace"),
            0x0F => Some("Tab"),
            0x10 => Some("Q"),
            0x11 => Some("W"),
            0x12 => Some("E"),
            0x13 => Some("R"),
            0x14 => Some("T"),
            0x15 => Some("Y"),
            0x16 => Some("U"),
            0x17 => Some("I"),
            0x18 => Some("O"),
            0x19 => Some("P"),
            0x1A => Some("["),
            0x1B => Some("]"),
            0x1C => Some("Enter"),
            0x1D => Some("LCtrl"),
            0x1E => Some("A"),
            0x1F => Some("S"),
            0x20 => Some("D"),
            0x21 => Some("F"),
            0x22 => Some("G"),
            0x23 => Some("H"),
            0x24 => Some("J"),
            0x25 => Some("K"),
            0x26 => Some("L"),
            0x27 => Some(";"),
            0x28 => Some("'"),
            0x29 => Some("`"),
            0x2A => Some("LShift"),
            0x2B => Some("\\"),
            0x2C => Some("Z"),
            0x2D => Some("X"),
            0x2E => Some("C"),
            0x2F => Some("V"),
            0x30 => Some("B"),
            0x31 => Some("N"),
            0x32 => Some("M"),
            0x33 => Some(","),
            0x34 => Some("."),
            0x35 => Some("/"),
            0x36 => Some("RShift"),
            0x38 => Some("LAlt"),
            0x39 => Some("Space"),
            0x3A => Some("Caps"),
            0x3B => Some("F1"),
            0x3C => Some("F2"),
            0x3D => Some("F3"),
            0x3E => Some("F4"),
            0x3F => Some("F5"),
            0x40 => Some("F6"),
            0x41 => Some("F7"),
            0x42 => Some("F8"),
            0x43 => Some("F9"),
            0x44 => Some("F10"),
            0x57 => Some("F11"),
            0x58 => Some("F12"),
            _ => None,
        }
    }
}

fn format_key_event(key: &str, down: bool, ts_us: u64) -> String {
    let key_json = serde_json::to_string(key).unwrap_or_else(|_| "\"\"".to_string());
    format!("{{\"key\":{key_json},\"down\":{down},\"ts_us\":{ts_us}}}")
}

fn current_ts_us() -> u64 {
    #[cfg(windows)]
    {
        win32_raw::qpc_us()
    }
    #[cfg(not(windows))]
    {
        static START: OnceLock<std::time::Instant> = OnceLock::new();
        START.get_or_init(std::time::Instant::now).elapsed().as_micros() as u64
    }
}

// ------------------------------------------------------------------ 4 Hz Full-Board Hall Sensor Probe

/// Light 4 Hz (once every 250 ms) read-only 61-key Hall sensor readout probe on
/// the separate Raw HID config interface (`MI_02` on LeiifaMLv2, `MI_01` on Stock 1.01).
/// Never touches the `MI_00` keyboard report interface, RGB, or flash.
/// Auto-detects both `LeiifaMLv2` (`373B:1123`, ~1.2 ms) and `Stock 1.01` (`373B:1122`, ~7.7 ms).
#[cfg(windows)]
fn spawn_sensor_probe(state: Arc<SharedState>) {
    struct ProbeMeta {
        fw_tag: &'static str,
        fw_name: String,
        pipeline: String,
    }

    enum ProbeTarget {
        Libhmk(madctl::libhmk::LibhmkDevice, ProbeMeta),
        Stock(madctl::device::Keyboard, ProbeMeta),
    }

    impl ProbeTarget {
        fn open_any(hid_api: &mut Option<hidapi::HidApi>) -> Option<Self> {
            if hid_api.is_none() {
                *hid_api = hidapi::HidApi::new().ok();
            }
            let api = hid_api.as_mut()?;
            if api.refresh_devices().is_err() {
                return None;
            }
            if let Ok(dev) = madctl::libhmk::LibhmkDevice::open_with(api) {
                // Silent warmup sweep so HID driver init never injects a fake startup spike.
                if dev.analog_info_array().is_ok() {
                    let tachyon = dev
                        .rgb_get_state_opt()
                        .ok()
                        .flatten()
                        .map(|s| s.tachyon_mode)
                        .unwrap_or(false);
                    let hyper = tachyon
                        && dev
                            .get_perf_config()
                            .ok()
                            .flatten()
                            .is_some_and(|p| p.hyper_tachyon && p.priority_key_count() > 0);
                    let pipeline = if hyper {
                        "HYPER-TACHYON · 12-21 kHz · STATIC RGB".to_string()
                    } else if tachyon {
                        "TACHYON · STATIC RGB · CONSTANT LAG".to_string()
                    } else {
                        "CONSTANT LAG · ZERO CLIFF · DMA RGB".to_string()
                    };
                    let meta = ProbeMeta {
                        fw_tag: "leiifa",
                        fw_name: "LeiifaMLv2".to_string(),
                        pipeline,
                    };
                    return Some(Self::Libhmk(dev, meta));
                }
            }
            if let Ok(mut kb) = madctl::device::Keyboard::open_with(api)
                && madctl::proto::live(&mut kb).is_ok()
            {
                let ver = madctl::proto::he_version(&mut kb)
                    .unwrap_or_else(|_| "1.01".to_string());
                let dz_part = madctl::proto::get_deadzone(&mut kb)
                    .ok()
                    .map(|dz| format!(" · DZ {:.2}mm", dz.top.max(dz.bottom)))
                    .unwrap_or_default();
                let meta = ProbeMeta {
                    fw_tag: "stock",
                    fw_name: format!("Stock {ver}"),
                    pipeline: format!("9-TAP 1.00ms · ±8 DB{dz_part}"),
                };
                return Some(Self::Stock(kb, meta));
            }
            None
        }

        fn meta(&self) -> &ProbeMeta {
            match self {
                Self::Libhmk(_, m) | Self::Stock(_, m) => m,
            }
        }

        fn sweep_us(&mut self) -> Result<u64> {
            let t0 = Instant::now();
            match self {
                Self::Libhmk(dev, _) => {
                    let _ = dev.analog_info_array()?;
                }
                Self::Stock(kb, _) => {
                    let _ = madctl::proto::live(kb)?;
                }
            }
            Ok((t0.elapsed().as_secs_f64() * 1_000_000.0).round() as u64)
        }
    }

    let _ = thread::Builder::new()
        .name("madctl-sensor-probe".into())
        .spawn(move || {
            let mut hid_api: Option<hidapi::HidApi> = hidapi::HidApi::new().ok();
            let mut target: Option<ProbeTarget> = None;
            let mut last_status_sent = "";
            let mut last_detected_fw: Option<&'static str> = None;

            loop {
                if !state.probe_enabled.load(Ordering::Relaxed) {
                    if target.is_some() {
                        // Immediately release the HID handle so leiifa60-he / web driver has zero conflict.
                        target = None;
                    }
                    if last_status_sent != "paused" {
                        state.broadcaster.send_json("{\"ping\":{\"status\":\"paused\"}}");
                        last_status_sent = "paused";
                    }
                    thread::sleep(Duration::from_millis(150));
                    continue;
                }

                if target.is_none() {
                    target = ProbeTarget::open_any(&mut hid_api);
                    if let Some(dev) = target.as_ref() {
                        let meta = dev.meta();
                        if last_detected_fw != Some(meta.fw_tag) {
                            last_detected_fw = Some(meta.fw_tag);
                            // Auto-sync HUD label & theme when physical firmware changes,
                            // unless the user explicitly set them via CLI or /api/config.
                            let sync_label = !state.user_set_label.load(Ordering::Relaxed);
                            let sync_theme = !state.user_set_theme.load(Ordering::Relaxed);
                            if (sync_label || sync_theme)
                                && let Ok(mut guard) = state.config.lock()
                            {
                                let prev = guard.clone();
                                if sync_label {
                                    guard.label = meta.fw_name.clone();
                                }
                                if sync_theme {
                                    guard.theme = meta.fw_tag.to_string();
                                }
                                *guard = guard.clone().normalized();
                                if *guard != prev {
                                    let ev = guard.to_sse_event();
                                    drop(guard);
                                    state.broadcaster.send_json(&ev);
                                }
                            }
                        }
                    } else {
                        if last_status_sent != "offline" {
                            state.broadcaster.send_json("{\"ping\":{\"status\":\"offline\"}}");
                            last_status_sent = "offline";
                        }
                        thread::sleep(Duration::from_millis(1000));
                        continue;
                    }
                }

                if let Some(dev) = target.as_mut() {
                    match dev.sweep_us() {
                        Ok(rtt_us) => {
                            last_status_sent = "ok";
                            let ts_us = current_ts_us();
                            let hz = (1_000_000u64 + rtt_us / 2).checked_div(rtt_us).unwrap_or(0);
                            let meta = dev.meta();
                            let fw_name_json = serde_json::to_string(&meta.fw_name)
                                .unwrap_or_else(|_| "\"\"".to_string());
                            let pipeline_json = serde_json::to_string(&meta.pipeline)
                                .unwrap_or_else(|_| "\"\"".to_string());
                            let payload = format!(
                                "{{\"ping\":{{\"status\":\"ok\",\"rtt_us\":{rtt_us},\"hz\":{hz},\"fw\":\"{}\",\"fw_name\":{fw_name_json},\"pipeline\":{pipeline_json},\"ts_us\":{ts_us}}}}}",
                                meta.fw_tag
                            );
                            state.broadcaster.send_json(&payload);
                            thread::sleep(Duration::from_millis(250));
                        }
                        Err(_) => {
                            target = None;
                            state.broadcaster.send_json("{\"ping\":{\"status\":\"offline\"}}");
                            last_status_sent = "offline";
                            thread::sleep(Duration::from_millis(800));
                        }
                    }
                }
            }
        });
}

// ------------------------------------------------------------------ Win32 Raw Input FFI

#[cfg(windows)]
mod win32_raw {
    use super::{OnceLock, RawInputMsg, map_scancode};
    use anyhow::{Result, bail};
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::ptr::{null, null_mut};
    use std::sync::mpsc::{self, SyncSender};
    use std::thread;

    type Hwnd = *mut c_void;
    type Hinstance = *mut c_void;
    type Handle = *mut c_void;
    type Atom = u16;
    type Bool = i32;

    const HWND_MESSAGE: Hwnd = (-3isize) as Hwnd;
    const WM_INPUT: u32 = 0x00FF;
    const RID_INPUT: u32 = 0x1000_0003;
    const RIM_TYPEKEYBOARD: u32 = 1;
    const RIDEV_INPUTSINK: u32 = 0x0000_0100;
    const HID_USAGE_PAGE_GENERIC: u16 = 0x01;
    const HID_USAGE_GENERIC_KEYBOARD: u16 = 0x06;
    const RI_KEY_BREAK: u16 = 0x0001;
    const RI_KEY_E0: u16 = 0x0002;
    const RI_KEY_E1: u16 = 0x0004;
    const VK_OVERRUN: u16 = 0x00FF;
    const THREAD_PRIORITY_ABOVE_NORMAL: i32 = 1;
    const SW_SHOWNORMAL: i32 = 1;

    #[repr(C)]
    struct WndClassExW {
        cb_size: u32,
        style: u32,
        lpfn_wnd_proc: Option<unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize>,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: Hinstance,
        h_icon: Handle,
        h_cursor: Handle,
        hbr_background: Handle,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
        h_icon_sm: Handle,
    }

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct Msg {
        hwnd: Hwnd,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt: Point,
    }

    #[repr(C)]
    struct RawInputDevice {
        us_usage_page: u16,
        us_usage: u16,
        dw_flags: u32,
        hwnd_target: Hwnd,
    }

    #[repr(C)]
    struct RawInputHeader {
        dw_type: u32,
        dw_size: u32,
        h_device: Handle,
        w_param: usize,
    }

    #[repr(C)]
    struct RawKeyboard {
        make_code: u16,
        flags: u16,
        reserved: u16,
        v_key: u16,
        message: u32,
        extra_information: u32,
    }

    #[repr(C)]
    struct RawInputKeyboard {
        header: RawInputHeader,
        keyboard: RawKeyboard,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(lp_module_name: *const u16) -> Hinstance;
        fn GetCurrentThread() -> Handle;
        fn SetThreadPriority(h_thread: Handle, n_priority: i32) -> Bool;
        fn QueryPerformanceCounter(lp_performance_count: *mut i64) -> Bool;
        fn QueryPerformanceFrequency(lp_frequency: *mut i64) -> Bool;
        fn GetLastError() -> u32;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn RegisterClassExW(lpwcx: *const WndClassExW) -> Atom;
        fn CreateWindowExW(
            dw_ex_style: u32,
            lp_class_name: *const u16,
            lp_window_name: *const u16,
            dw_style: u32,
            x: i32,
            y: i32,
            n_width: i32,
            n_height: i32,
            h_wnd_parent: Hwnd,
            h_menu: Handle,
            h_instance: Hinstance,
            lp_param: *mut c_void,
        ) -> Hwnd;
        fn DefWindowProcW(hwnd: Hwnd, msg: u32, w_param: usize, l_param: isize) -> isize;
        fn GetMessageW(
            lp_msg: *mut Msg,
            hwnd: Hwnd,
            w_msg_filter_min: u32,
            w_msg_filter_max: u32,
        ) -> Bool;
        fn TranslateMessage(lp_msg: *const Msg) -> Bool;
        fn DispatchMessageW(lp_msg: *const Msg) -> isize;
        fn RegisterRawInputDevices(
            p_raw_input_devices: *const RawInputDevice,
            ui_num_devices: u32,
            cb_size: u32,
        ) -> Bool;
        fn GetRawInputData(
            h_raw_input: Handle,
            ui_command: u32,
            p_data: *mut c_void,
            pcb_size: *mut u32,
            cb_size_header: u32,
        ) -> u32;
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteW(
            hwnd: Hwnd,
            lp_operation: *const u16,
            lp_file: *const u16,
            lp_parameters: *const u16,
            lp_directory: *const u16,
            n_show_cmd: i32,
        ) -> isize;
    }

    pub fn shell_open_url(url: &str) -> Result<()> {
        let op = utf16_null("open");
        let wide_url = utf16_null(url);
        let ret = unsafe {
            ShellExecuteW(
                null_mut(),
                op.as_ptr(),
                wide_url.as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            )
        };
        if ret <= 32 {
            bail!("ShellExecuteW failed (code {ret})");
        }
        Ok(())
    }

    static QPC_BASE: OnceLock<(i64, i64)> = OnceLock::new();

    /// High-resolution monotonic timestamp in microseconds from `QueryPerformanceCounter`.
    pub fn qpc_us() -> u64 {
        let &(freq, start) = QPC_BASE.get_or_init(|| {
            let mut f = 1i64;
            let mut s = 0i64;
            unsafe {
                QueryPerformanceFrequency(&mut f);
                QueryPerformanceCounter(&mut s);
            }
            (f.max(1), s)
        });
        let mut now = start;
        unsafe {
            QueryPerformanceCounter(&mut now);
        }
        let delta = now.saturating_sub(start).max(0) as u128;
        ((delta * 1_000_000) / (freq as u128)) as u64
    }

    thread_local! {
        static RAW_TX: RefCell<Option<SyncSender<RawInputMsg>>> = const { RefCell::new(None) };
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: Hwnd,
        msg: u32,
        w_param: usize,
        l_param: isize,
    ) -> isize {
        if msg == WM_INPUT {
            let ts_us = qpc_us();
            let mut buf = [0u64; 16];
            let mut size = size_of::<[u64; 16]>() as u32;
            let copied = unsafe {
                GetRawInputData(
                    l_param as Handle,
                    RID_INPUT,
                    buf.as_mut_ptr() as *mut c_void,
                    &mut size,
                    size_of::<RawInputHeader>() as u32,
                )
            };
            if copied != u32::MAX && (copied as usize) >= size_of::<RawInputKeyboard>() {
                let raw = unsafe { &*(buf.as_ptr() as *const RawInputKeyboard) };
                if raw.header.dw_type == RIM_TYPEKEYBOARD {
                    let kb = &raw.keyboard;
                    if kb.v_key != VK_OVERRUN && (kb.flags & RI_KEY_E1) == 0 {
                        let is_e0 = (kb.flags & RI_KEY_E0) != 0;
                        let down = (kb.flags & RI_KEY_BREAK) == 0;
                        if let Some(key_id) = map_scancode(kb.make_code, is_e0) {
                            // Zero mutex locking / zero allocation on the Win32 message thread.
                            RAW_TX.with(|cell| {
                                if let Some(tx) = cell.borrow().as_ref() {
                                    let _ = tx.try_send(RawInputMsg::Key { key_id, down, ts_us });
                                }
                            });
                        }
                    }
                }
            }
            return 0;
        }
        unsafe { DefWindowProcW(hwnd, msg, w_param, l_param) }
    }

    fn utf16_null(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn spawn_listener(dispatch_tx: SyncSender<RawInputMsg>) -> Result<()> {
        // Initialize QPC baseline on the main thread too so API resets share the same epoch.
        let _ = qpc_us();

        let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<()>>(1);
        thread::Builder::new()
            .name("madctl-rawinput".into())
            .spawn(move || {
                // Slightly elevated priority for crisp WM_INPUT timestamps without
                // risking TIME_CRITICAL priority inversion against audio/game threads.
                unsafe {
                    SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
                }

                RAW_TX.with(|cell| {
                    *cell.borrow_mut() = Some(dispatch_tx);
                });

                let setup: Result<()> = (|| {
                    let h_instance = unsafe { GetModuleHandleW(null()) };
                    let class_name = utf16_null("MadctlOverlayRawInputClass");
                    let wc = WndClassExW {
                        cb_size: size_of::<WndClassExW>() as u32,
                        style: 0,
                        lpfn_wnd_proc: Some(wnd_proc),
                        cb_cls_extra: 0,
                        cb_wnd_extra: 0,
                        h_instance,
                        h_icon: null_mut(),
                        h_cursor: null_mut(),
                        hbr_background: null_mut(),
                        lpsz_menu_name: null(),
                        lpsz_class_name: class_name.as_ptr(),
                        h_icon_sm: null_mut(),
                    };
                    let atom = unsafe { RegisterClassExW(&wc) };
                    if atom == 0 {
                        let err = unsafe { GetLastError() };
                        // ERROR_CLASS_ALREADY_EXISTS (1410) is benign if reused.
                        if err != 1410 {
                            bail!("RegisterClassExW failed (win32 error {err})");
                        }
                    }

                    let hwnd = unsafe {
                        CreateWindowExW(
                            0,
                            class_name.as_ptr(),
                            class_name.as_ptr(),
                            0,
                            0,
                            0,
                            0,
                            0,
                            HWND_MESSAGE,
                            null_mut(),
                            h_instance,
                            null_mut(),
                        )
                    };
                    if hwnd.is_null() {
                        let err = unsafe { GetLastError() };
                        bail!("CreateWindowExW(HWND_MESSAGE) failed (win32 error {err})");
                    }

                    let rid = RawInputDevice {
                        us_usage_page: HID_USAGE_PAGE_GENERIC,
                        us_usage: HID_USAGE_GENERIC_KEYBOARD,
                        dw_flags: RIDEV_INPUTSINK,
                        hwnd_target: hwnd,
                    };
                    let ok = unsafe {
                        RegisterRawInputDevices(
                            &rid,
                            1,
                            size_of::<RawInputDevice>() as u32,
                        )
                    };
                    if ok == 0 {
                        let err = unsafe { GetLastError() };
                        bail!("RegisterRawInputDevices failed (win32 error {err})");
                    }
                    Ok(())
                })();

                match setup {
                    Ok(()) => {
                        let _ = ready_tx.send(Ok(()));
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                        return;
                    }
                }

                let mut msg = Msg {
                    hwnd: null_mut(),
                    message: 0,
                    w_param: 0,
                    l_param: 0,
                    time: 0,
                    pt: Point { x: 0, y: 0 },
                };
                loop {
                    let ret = unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) };
                    if ret <= 0 {
                        break;
                    }
                    unsafe {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            })?;

        ready_rx
            .recv()
            .unwrap_or_else(|_| bail!("raw input thread exited unexpectedly"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_normalization_and_defaults() {
        let cfg = OverlayConfig {
            label: "  ".into(),
            keys: " b , , c ".into(),
            layout: "FULL".into(),
            theme: "STOCK".into(),
            scale: "1.25".into(),
            probe: false,
        }
        .normalized();
        assert_eq!(cfg.label, "LeiifaMLv2");
        assert_eq!(cfg.keys, "b,c");
        assert_eq!(cfg.layout, "full");
        assert_eq!(cfg.theme, "stock");
        assert_eq!(cfg.scale, "1.25");
        assert!(!cfg.probe);

        let fallback = OverlayConfig {
            label: "Custom".into(),
            keys: "".into(),
            layout: "unknown".into(),
            theme: "weird".into(),
            scale: "9.9".into(),
            probe: true,
        }
        .normalized();
        assert_eq!(fallback.keys, "B,C");
        assert_eq!(fallback.layout, "compact");
        assert_eq!(fallback.theme, "leiifa");
        assert_eq!(fallback.scale, "1.0");
        assert!(fallback.probe);
    }

    #[test]
    fn scancode_mapping_covers_core_60_ansi_and_f9() {
        assert_eq!(map_scancode(0x30, false), Some("B"));
        assert_eq!(map_scancode(0x2E, false), Some("C"));
        assert_eq!(map_scancode(0x2C, false), Some("Z"));
        assert_eq!(map_scancode(0x2D, false), Some("X"));
        assert_eq!(map_scancode(0x11, false), Some("W"));
        assert_eq!(map_scancode(0x1E, false), Some("A"));
        assert_eq!(map_scancode(0x1F, false), Some("S"));
        assert_eq!(map_scancode(0x20, false), Some("D"));
        assert_eq!(map_scancode(0x39, false), Some("Space"));
        assert_eq!(map_scancode(0x1D, false), Some("LCtrl"));
        assert_eq!(map_scancode(0x1D, true), Some("RCtrl"));
        assert_eq!(map_scancode(0x38, false), Some("LAlt"));
        assert_eq!(map_scancode(0x38, true), Some("RAlt"));
        assert_eq!(map_scancode(0x2A, false), Some("LShift"));
        assert_eq!(map_scancode(0x36, false), Some("RShift"));
        assert_eq!(map_scancode(0x2A, true), None);
        assert_eq!(map_scancode(0x43, false), Some("F9"));
        assert_eq!(map_scancode(0x1C, false), Some("Enter"));
        assert_eq!(map_scancode(0x1C, true), Some("NumEnter"));
    }

    #[test]
    fn safe_inline_json_escapes_script_comment_and_amp() {
        let cfg = OverlayConfig {
            label: "a</script><!--x&y-->b".into(),
            ..OverlayConfig::default()
        };
        let inline = cfg.to_safe_inline_json();
        assert!(!inline.contains('<'));
        assert!(!inline.contains('>'));
        assert!(!inline.contains('&'));
        assert!(inline.contains("\\u003c/script\\u003e"));
        assert!(inline.contains("\\u003c!--x\\u0026y--\\u003e"));
        let decoded: OverlayConfig = serde_json::from_str(&inline).unwrap();
        assert_eq!(decoded.label, cfg.label);

        let rendered = render_html("const x = __OVERLAY_CONFIG_JSON__;", &cfg);
        assert!(!rendered.contains("</script>"));
        assert!(!rendered.contains("<!--"));
    }

    #[test]
    fn origin_validation_allows_same_origin_and_blocks_cross_origin() {
        assert!(is_allowed_origin(None, 9001));
        assert!(is_allowed_origin(Some("http://127.0.0.1:9001"), 9001));
        assert!(is_allowed_origin(Some("http://localhost:9001"), 9001));
        assert!(is_allowed_origin(Some("HTTP://LOCALHOST:9001"), 9001));
        assert!(!is_allowed_origin(Some("https://evil.example"), 9001));
        assert!(!is_allowed_origin(Some("http://127.0.0.1:9999"), 9001));
        assert!(!is_allowed_origin(Some("http://localhost.evil.com"), 9001));
        assert!(!is_allowed_origin(Some("http://localhost:9001.evil.com"), 9001));
        assert!(!is_allowed_origin(Some("null"), 9001));
    }

    #[test]
    fn http_parser_enforces_header_and_body_limits() {
        let huge_hdr = format!("GET / HTTP/1.1\r\nX-Pad: {}\r\n\r\n", "a".repeat(MAX_HEADER_BYTES + 16));
        let mut cursor = std::io::Cursor::new(huge_hdr.as_bytes());
        assert!(matches!(parse_http_request_from(&mut cursor), Err(ParseError::HeadersTooLarge)));

        let huge_body = format!("POST /api/config HTTP/1.1\r\nContent-Length: {}\r\n\r\n", MAX_BODY_BYTES + 1);
        let mut cursor2 = std::io::Cursor::new(huge_body.as_bytes());
        assert!(matches!(parse_http_request_from(&mut cursor2), Err(ParseError::PayloadTooLarge)));

        let ok_req = b"POST /api/reset HTTP/1.1\r\nOrigin: http://127.0.0.1:9001\r\nContent-Length: 2\r\n\r\n{}";
        let mut cursor3 = std::io::Cursor::new(&ok_req[..]);
        let parsed = parse_http_request_from(&mut cursor3).ok().flatten().unwrap();
        assert_eq!(parsed.method, "POST");
        assert_eq!(parsed.path, "/api/reset");
        assert_eq!(parsed.origin.as_deref(), Some("http://127.0.0.1:9001"));
        assert_eq!(parsed.body, b"{}");
    }

    #[test]
    fn key_event_json_escapes_backslash() {
        let ev = format_key_event("\\", true, 12345);
        let parsed: serde_json::Value = serde_json::from_str(&ev).unwrap();
        assert_eq!(parsed["key"], "\\");
        assert_eq!(parsed["down"], true);
        assert_eq!(parsed["ts_us"], 12345);
    }
}
