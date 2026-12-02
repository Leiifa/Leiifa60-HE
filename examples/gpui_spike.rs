//! GPUI feasibility spike for the madctl GUI overhaul (docs/GUI-OVERHAUL.md).
//!
//! READ-ONLY. It connects, reads the firmware version and every key's
//! actuation point, rapid trigger and switch type, and polls live key depth on
//! the Actuation Point page. It never sends a write.
//!
//!   cargo run --example gpui_spike --features gpui-spike
//!   cargo run --example gpui_spike --features gpui-spike -- --page actuation --select ZXCVB
//!   (pages: quick, actuation, lighting, switch; add --look white for the white keyboard)
//!
//! Click a key to select it, drag across keys to select many, drag starting on
//! a selected key to deselect. The keyboard picture is MADLIONS's own render
//! (assets/README.md), split by tools/make_light_mask.py into an unlit base and
//! a light mask; each key's light is recoloured with the keyboard's own colours.
//! Icons come from Windows' own icon font.

use gpui::{
    AnyElement, App, Application, Bounds, Context, FontWeight, Hsla, Image, ImageFormat, MouseButton, MouseDownEvent,
    MouseMoveEvent, ObjectFit, RenderImage, SharedString, TitlebarOptions, Window, WindowBounds, WindowOptions, div, img,
    prelude::*, px, rgb, rgba, size,
};
use madctl::features::lighting::{self, CustomColors, Effect, LightInfo};
use madctl::device::Keyboard;
use madctl::features::firmware;
use madctl::features::keymap::LAYOUT;
use madctl::proto::{self, LiveKey, Rt};
use madctl::switches;
use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

// ---------------------------------------------------------------- theme
// Dark theme with a yellow accent, matched by eye to the reference screenshots.
const BG: u32 = 0x1c1d20; // window
const RAIL: u32 = 0x161719; // icon rail
const PANEL: u32 = 0x232428; // sidebar, top bar, cards
const PANEL_HI: u32 = 0x2e2f34; // active sidebar item, buttons
const PANEL_HOVER: u32 = 0x37383e;
const KEY_EDGE: u32 = 0x3a3c42;
const ACCENT: u32 = 0xf3d660; // yellow
const ON_ACCENT: u32 = 0x1a1a1a;
const TEXT: u32 = 0xeeeeef;
const MUTED: u32 = 0x9d9ea4;
const FAINT: u32 = 0x5d5e64;
const OK: u32 = 0x5ec27a;
const WARN: u32 = 0xe6a23c;
const BAD: u32 = 0xe06464;

const ICONS: &str = "Segoe Fluent Icons";

// The keyboard picture and where its keys are (see assets/README.md).
static KB_BLACK: &[u8] = include_bytes!("../assets/mad60-he-v2-black-base.png");
static KB_WHITE: &[u8] = include_bytes!("../assets/mad60-he-v2-white-base.png");
static LIGHT_BLACK: &[u8] = include_bytes!("../assets/mad60-he-v2-black-light.png");
static LIGHT_WHITE: &[u8] = include_bytes!("../assets/mad60-he-v2-white-light.png");
const PIC_W: f32 = 1000.0;
const PIC_H: f32 = 384.0;
const PIC_X0: f32 = 36.0;
const PIC_Y0: f32 = 18.0;
const PIC_UNIT: f32 = 63.0;

/// Key width in units as drawn on the picture (standard 60 % layout).
fn pic_width(row: u8, col: u8) -> f32 {
    match (row, col) {
        (0, 13) => 2.0,
        (1, 0) | (1, 13) => 1.5,
        (2, 0) => 1.75,
        (2, 13) => 2.25,
        (3, 1) => 2.25,
        (3, 13) => 2.75,
        (4, 6) => 6.25,
        (4, _) => 1.25,
        _ => 1.0,
    }
}

/// Matrix index of the key under each picture pixel (pixels between keys and
/// on the case go to the nearest key, so its glow gets that key's colour).
fn pixel_keys() -> Vec<u8> {
    let (w, h) = (PIC_W as usize, PIC_H as usize);
    let mut rows: Vec<Vec<(f32, f32, u8)>> = vec![Vec::new(); 5];
    for row in 0..5u8 {
        let mut ks: Vec<_> = LAYOUT.iter().filter(|k| k.row == row).collect();
        ks.sort_by_key(|k| k.col);
        let mut x = 0.0;
        for k in ks {
            let wu = pic_width(row, k.col);
            rows[row as usize].push((x, x + wu, (row as usize * proto::COLS + k.col as usize) as u8));
            x += wu;
        }
    }
    let mut out = vec![0u8; w * h];
    for py in 0..h {
        let row = (((py as f32 - PIC_Y0) / PIC_UNIT).floor().clamp(0.0, 4.0)) as usize;
        for px_ in 0..w {
            let u = ((px_ as f32 - PIC_X0) / PIC_UNIT).clamp(0.0, 14.999);
            let k = rows[row].iter().find(|(a, b, _)| u >= *a && u < *b).or(rows[row].last()).unwrap();
            out[py * w + px_] = k.2;
        }
    }
    out
}

fn decode_mask(bytes: &[u8]) -> Vec<u8> {
    image::load_from_memory_with_format(bytes, image::ImageFormat::Png).expect("light mask").to_luma8().into_raw()
}

/// The light layer: each pixel gets its key's colour, with the mask as opacity.
fn build_light(mask: &[u8], keys: &[u8], colors: &[[u8; 3]], brightness: f32) -> Arc<RenderImage> {
    let (w, h) = (PIC_W as u32, PIC_H as u32);
    let mut buf = vec![0u8; mask.len() * 4];
    for (i, px_) in buf.chunks_exact_mut(4).enumerate() {
        let c = colors[keys[i] as usize];
        // GPUI wants BGRA
        px_[0] = c[2];
        px_[1] = c[1];
        px_[2] = c[0];
        px_[3] = (mask[i] as f32 * brightness).min(255.0) as u8;
    }
    let frame = image::Frame::new(image::RgbaImage::from_raw(w, h, buf).expect("light buffer"));
    Arc::new(RenderImage::new(vec![frame]))
}

fn hsv(h: f32) -> [u8; 3] {
    let i = (h * 6.0).floor() as i32;
    let f = h * 6.0 - i as f32;
    let (q, t) = ((1.0 - f) * 255.0, f * 255.0);
    let (r, g, b) = match i.rem_euclid(6) {
        0 => (255.0, t, 0.0),
        1 => (q, 255.0, 0.0),
        2 => (0.0, 255.0, t),
        3 => (0.0, q, 255.0),
        4 => (t, 0.0, 255.0),
        _ => (255.0, 0.0, q),
    };
    [r as u8, g as u8, b as u8]
}

fn icon(cp: char) -> gpui::Div {
    div().font_family(ICONS).child(cp.to_string())
}

// ---------------------------------------------------------------- device thread

enum Msg {
    Connected { product: String, he: String, verified: bool },
    NotConnected(String),
    Actuation(Vec<f32>),
    Rt(Vec<Rt>),
    SwitchTypes(Vec<u8>),
    Lighting(LightInfo, CustomColors),
    Live(Vec<LiveKey>),
}

/// Owns the keyboard. Reads only. Keeps USB off the UI thread.
fn device_thread(tx: Sender<Msg>, want_live: Arc<AtomicBool>) {
    loop {
        let mut kb = match Keyboard::open() {
            Ok(kb) => kb,
            Err(e) => {
                if tx.send(Msg::NotConnected(format!("{e:#}"))).is_err() {
                    return;
                }
                std::thread::sleep(Duration::from_secs(2));
                continue;
            }
        };
        let r: anyhow::Result<()> = (|| {
            let he = proto::he_version(&mut kb)?;
            let verified = firmware::capabilities(&he).verified_on != "unknown";
            let _ = tx.send(Msg::Connected { product: kb.product.clone(), he, verified });
            let _ = tx.send(Msg::Actuation(proto::get_actuation_all(&mut kb)?));
            let _ = tx.send(Msg::Rt(proto::get_rt_all(&mut kb)?));
            let _ = tx.send(Msg::SwitchTypes(proto::get_switch_types(&mut kb)?));
            let _ = tx.send(Msg::Lighting(lighting::get_light_info(&mut kb)?, lighting::get_custom_colors(&mut kb)?));
            loop {
                if want_live.load(Ordering::Relaxed) {
                    if tx.send(Msg::Live(proto::live(&mut kb)?)).is_err() {
                        return Ok(());
                    }
                    std::thread::sleep(Duration::from_millis(15));
                } else {
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        })();
        match r {
            Ok(()) => return, // UI closed
            Err(e) => {
                let _ = tx.send(Msg::NotConnected(format!("{e:#}")));
                std::thread::sleep(Duration::from_secs(1));
            }
        }
    }
}

// ---------------------------------------------------------------- app state

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Quick,
    Actuation,
    Lighting,
    Switch,
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Page::Quick => "Quick Settings",
            Page::Actuation => "Actuation Point",
            Page::Lighting => "Lighting",
            Page::Switch => "Switch Selector",
        }
    }
}

struct Spike {
    page: Page,
    rail: usize,
    selected: BTreeSet<usize>, // index into LAYOUT
    /// While the left button is held: true = drag adds keys, false = removes.
    drag: Option<bool>,
    conn: Option<(String, String, bool)>,
    conn_err: Option<String>,
    actuation: Option<Vec<f32>>,
    rt: Option<Vec<Rt>>,
    switch_types: Option<Vec<u8>>,
    live: Option<Vec<LiveKey>>,
    live_frames: u32,
    want_live: Arc<AtomicBool>,
    /// Keyboard picture: true = white case and caps, false = black.
    white: bool,
    black_pic: Arc<Image>,
    white_pic: Arc<Image>,
    light_info: Option<LightInfo>,
    custom: Option<CustomColors>,
    /// Colours picked on the Lighting page: shown only, never sent (spike).
    preview: Option<Vec<[u8; 3]>>,
    masks: [Vec<u8>; 2],
    pixel_keys: Vec<u8>,
    light: Option<Arc<RenderImage>>,
}

fn idx(k: usize) -> usize {
    proto::key_index(LAYOUT[k].row as usize, LAYOUT[k].col as usize)
}

impl Spike {
    fn new(cx: &mut Context<Self>, page: Page, preselect: &str, white: bool) -> Self {
        let (tx, rx) = channel();
        let want_live = Arc::new(AtomicBool::new(page == Page::Actuation));
        let wl = want_live.clone();
        std::thread::Builder::new().name("keyboard".into()).spawn(move || device_thread(tx, wl)).unwrap();
        Self::pump(rx, cx);
        let selected = LAYOUT
            .iter()
            .enumerate()
            .filter(|(_, k)| k.label.len() == 1 && preselect.contains(k.label))
            .map(|(i, _)| i)
            .collect();
        Self {
            page,
            rail: if page == Page::Switch { 1 } else { 0 },
            selected,
            drag: None,
            conn: None,
            conn_err: None,
            actuation: None,
            rt: None,
            switch_types: None,
            live: None,
            live_frames: 0,
            want_live,
            white,
            black_pic: Arc::new(Image::from_bytes(ImageFormat::Png, KB_BLACK.to_vec())),
            white_pic: Arc::new(Image::from_bytes(ImageFormat::Png, KB_WHITE.to_vec())),
            light_info: None,
            custom: None,
            preview: None,
            masks: [decode_mask(LIGHT_BLACK), decode_mask(LIGHT_WHITE)],
            pixel_keys: pixel_keys(),
            light: None,
        }
    }

    /// Move device messages into the view (~60 Hz). The real app awaits a
    /// channel instead of ticking (see the plan, "The keyboard thread").
    fn pump(rx: Receiver<Msg>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(16)).await;
                let msgs: Vec<Msg> = rx.try_iter().collect();
                if msgs.is_empty() {
                    continue;
                }
                let alive = this.update(cx, |s, cx| {
                    for m in msgs {
                        s.apply(m);
                    }
                    cx.notify();
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn apply(&mut self, m: Msg) {
        match m {
            Msg::Connected { product, he, verified } => {
                self.conn = Some((product, he, verified));
                self.conn_err = None;
            }
            Msg::NotConnected(e) => {
                self.conn = None;
                self.conn_err = Some(e);
            }
            Msg::Actuation(v) => self.actuation = Some(v),
            Msg::Rt(v) => self.rt = Some(v),
            Msg::SwitchTypes(v) => self.switch_types = Some(v),
            Msg::Lighting(li, cc) => {
                self.light_info = Some(li);
                self.custom = Some(cc);
                self.relight();
            }
            Msg::Live(v) => {
                self.live = Some(v);
                self.live_frames += 1;
            }
        }
    }

    /// Each matrix position's colour as the keyboard shows it now (or the preview).
    fn key_colors(&self) -> Vec<[u8; 3]> {
        if let Some(p) = &self.preview {
            return p.clone();
        }
        let mut out = vec![[0u8; 3]; proto::KEYS];
        if let Some(li) = &self.light_info {
            for (i, c) in out.iter_mut().enumerate() {
                let (r, col) = (i / proto::COLS, i % proto::COLS);
                let rgb_ = match li.effect {
                    Effect::Off => lighting::Rgb::new(0, 0, 0),
                    Effect::Custom => self.custom.as_ref().map(|cc| cc.rows[r][col]).unwrap_or(li.color),
                    _ => li.color,
                };
                *c = [rgb_.r, rgb_.g, rgb_.b];
            }
        }
        out
    }

    fn relight(&mut self) {
        let bright = self.light_info.map(|li| li.brightness as f32 / 200.0).unwrap_or(1.0).clamp(0.3, 1.0);
        let mask = &self.masks[self.white as usize];
        self.light = Some(build_light(mask, &self.pixel_keys, &self.key_colors(), if self.white { bright * 1.4 } else { bright * 1.6 }));
    }

    /// Lighting page swatch: colour the selected keys (all keys if none).
    fn paint(&mut self, f: impl Fn(usize) -> [u8; 3]) {
        let mut cols = self.key_colors();
        for k in 0..LAYOUT.len() {
            if self.selected.is_empty() || self.selected.contains(&k) {
                cols[idx(k)] = f(k);
            }
        }
        self.preview = Some(cols);
        self.relight();
    }

    fn picture(&self) -> Arc<Image> {
        if self.white { self.white_pic.clone() } else { self.black_pic.clone() }
    }

    fn set_page(&mut self, p: Page) {
        self.page = p;
        self.want_live.store(p == Page::Actuation, Ordering::Relaxed);
    }

    fn sel_values<T: Copy>(&self, v: &Option<Vec<T>>) -> Vec<T> {
        v.as_ref().map(|v| self.selected.iter().map(|&k| v[idx(k)]).collect()).unwrap_or_default()
    }
}

/// Switch type → colour of the little switch drawn on each key.
fn switch_color(t: u8) -> u32 {
    match t {
        3 => 0x5aa9c9, // blue
        4 => 0x8d8f96, // factory: grey
        5 => 0xe0a54a, // amber
        _ => 0xa07ad6,
    }
}

/// The English part of a switch-type name, e.g. "Hejin Magnetic Amber".
fn switch_name(t: &switches::SwitchType) -> String {
    let n = t.name;
    match (n.find('('), n.find(')')) {
        (Some(a), Some(b)) if b > a => n[a + 1..b].to_string(),
        _ => n.to_string(),
    }
}

// ---------------------------------------------------------------- small widgets

fn button(id: &'static str, label: &str, enabled: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .px_3()
        .py(px(7.))
        .rounded_md()
        .bg(rgb(PANEL_HI))
        .text_sm()
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(if enabled { TEXT } else { FAINT }))
        .when(enabled, |d| d.cursor_pointer().hover(|s| s.bg(rgb(PANEL_HOVER))))
        .child(label.to_string())
}

fn help_dot() -> gpui::Div {
    div()
        .size(px(16.))
        .rounded_full()
        .border_1()
        .border_color(rgb(MUTED))
        .text_color(rgb(MUTED))
        .text_size(px(11.))
        .flex()
        .items_center()
        .justify_center()
        .child("?")
}

/// Pill toggle with ✓ / ✕ like the reference.
fn toggle(on: bool, enabled: bool) -> gpui::Div {
    let knob = div().size(px(18.)).rounded_full().bg(rgb(if on { ON_ACCENT } else { 0x1c1d20 }));
    let mark = div()
        .font_family(ICONS)
        .text_size(px(10.))
        .text_color(rgb(if on { ON_ACCENT } else { MUTED }))
        .child(if on { "\u{E73E}" } else { "\u{E711}" });
    div()
        .flex()
        .items_center()
        .justify_between()
        .px(px(4.))
        .w(px(48.))
        .h(px(26.))
        .rounded_full()
        .bg(rgb(if on { ACCENT } else { 0x3a3b40 }))
        .when(!enabled, |d| d.opacity(0.45))
        .map(|d| if on { d.child(div().pl_1().child(mark)).child(knob) } else { d.child(knob).child(div().pr_1().child(mark)) })
}

/// Number box with a unit, e.g. [1.60] mm.
fn number_box(v: Option<f32>, enabled: bool) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(
            div()
                .w(px(64.))
                .py(px(7.))
                .rounded_md()
                .bg(rgb(0x18191b))
                .border_1()
                .border_color(rgb(KEY_EDGE))
                .text_sm()
                .flex()
                .justify_center()
                .text_color(rgb(if enabled { TEXT } else { FAINT }))
                .child(v.map(|v| format!("{v:.2}")).unwrap_or_else(|| if enabled { "mixed".into() } else { "–".into() })),
        )
        .child(div().text_sm().text_color(rgb(MUTED)).child("mm"))
}

/// Vertical slider like the reference's actuation control: yellow from the top
/// down to the thumb.
fn vslider(frac: Option<f32>, enabled: bool) -> gpui::Div {
    let h = 104.0;
    let y = frac.unwrap_or(0.0).clamp(0.0, 1.0) * h;
    div()
        .relative()
        .w(px(18.))
        .h(px(h))
        .child(div().absolute().left(px(7.)).w(px(4.)).h(px(h)).rounded_full().bg(rgb(0x3a3b40)))
        .when(enabled, |d| d.child(div().absolute().left(px(7.)).w(px(4.)).h(px(y)).rounded_full().bg(rgb(ACCENT))))
        .child(
            div()
                .absolute()
                .left(px(0.))
                .top(px((y - 9.0).max(0.0)))
                .size(px(18.))
                .rounded_full()
                .bg(rgb(BG))
                .border_2()
                .border_color(rgb(if enabled { ACCENT } else { FAINT })),
        )
}

/// Horizontal slider.
fn hslider(frac: Option<f32>, enabled: bool, w: f32) -> gpui::Div {
    let x = frac.unwrap_or(0.0).clamp(0.0, 1.0) * w;
    div()
        .relative()
        .w(px(w))
        .h(px(18.))
        .child(div().absolute().top(px(7.)).w(px(w)).h(px(4.)).rounded_full().bg(rgb(0x3a3b40)))
        .when(enabled, |d| d.child(div().absolute().top(px(7.)).w(px(x)).h(px(4.)).rounded_full().bg(rgb(ACCENT))))
        .child(
            div()
                .absolute()
                .top(px(0.))
                .left(px((x - 9.0).max(0.0)))
                .size(px(18.))
                .rounded_full()
                .bg(rgb(BG))
                .border_2()
                .border_color(rgb(if enabled { ACCENT } else { FAINT })),
        )
}

fn chip(t: &str) -> gpui::Div {
    div()
        .px(px(6.))
        .py(px(1.))
        .rounded_sm()
        .bg(rgb(0x3a3b40))
        .text_size(px(11.))
        .font_weight(FontWeight::BOLD)
        .text_color(rgb(MUTED))
        .child(t.to_string())
}

fn badge(t: &str) -> gpui::Div {
    div()
        .px(px(6.))
        .py(px(1.))
        .rounded_sm()
        .bg(rgb(ACCENT))
        .text_size(px(10.))
        .font_weight(FontWeight::BOLD)
        .text_color(rgb(ON_ACCENT))
        .child(t.to_string())
}

/// A simple switch drawn in code: stem, top housing, bottom housing, pins.
fn switch_art(color: u32, scale: f32) -> gpui::Div {
    let w = 64.0 * scale;
    div()
        .relative()
        .w(px(w))
        .h(px(78.0 * scale))
        .child(div().absolute().left(px(w * 0.38)).top(px(0.)).w(px(w * 0.24)).h(px(22.0 * scale)).rounded_sm().bg(rgb(color)))
        .child(div().absolute().left(px(0.)).top(px(18.0 * scale)).w(px(w)).h(px(26.0 * scale)).rounded_md().bg(rgb(0xb9bbc2)))
        .child(div().absolute().left(px(w * 0.06)).top(px(42.0 * scale)).w(px(w * 0.88)).h(px(26.0 * scale)).rounded_md().bg(rgb(0x5c5e66)))
        .child(div().absolute().left(px(w * 0.22)).top(px(66.0 * scale)).w(px(4.0 * scale)).h(px(12.0 * scale)).bg(rgb(0x8a8c93)))
        .child(div().absolute().left(px(w * 0.72)).top(px(66.0 * scale)).w(px(4.0 * scale)).h(px(12.0 * scale)).bg(rgb(0x8a8c93)))
}

fn card() -> gpui::Div {
    div().flex().flex_col().gap_3().flex_1().min_w_0().min_h(px(340.)).p_6().rounded_lg().bg(rgb(PANEL))
}

fn card_title(t: &str, help: bool, enabled: bool) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .text_size(px(20.))
        .font_weight(FontWeight::BOLD)
        .text_color(rgb(if enabled { TEXT } else { MUTED }))
        .child(t.to_string())
        .when(help, |d| d.child(help_dot()))
}

fn body_text(t: &str, enabled: bool) -> gpui::Div {
    div().text_size(px(15.)).line_height(px(22.)).text_color(rgb(if enabled { 0xcfd0d4 } else { MUTED })).child(t.to_string())
}

fn caps_label(t: &str) -> gpui::Div {
    div().text_size(px(13.)).font_weight(FontWeight::BOLD).text_color(rgb(0xcfd0d4)).child(t.to_string())
}

fn same<T: PartialEq + Copy>(v: &[T]) -> Option<T> {
    let f = *v.first()?;
    v.iter().all(|x| *x == f).then_some(f)
}

// ---------------------------------------------------------------- layout

impl Spike {
    fn rail(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let items = [('\u{E765}', "Keyboard"), ('\u{E713}', "Settings"), ('\u{E897}', "Help")];
        div()
            .flex()
            .flex_col()
            .flex_none()
            .items_center()
            .gap_1()
            .w(px(70.))
            .pt_3()
            .bg(rgb(RAIL))
            .child(
                // own placeholder mark: no third-party logo
                div()
                    .size(px(38.))
                    .mb_5()
                    .rounded_lg()
                    .border_2()
                    .border_color(rgb(TEXT))
                    .flex()
                    .items_center()
                    .justify_center()
                    .font_weight(FontWeight::BOLD)
                    .child("m"),
            )
            .children(items.iter().enumerate().map(|(i, (glyph, name))| {
                let active = self.rail == i;
                div()
                    .id(("rail", i))
                    .w(px(60.))
                    .py(px(7.))
                    .rounded_md()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .text_size(px(11.))
                    .cursor_pointer()
                    .text_color(rgb(if active { TEXT } else { MUTED }))
                    .when(active, |d| d.bg(rgb(PANEL_HI)))
                    .hover(|s| s.bg(rgb(PANEL_HI)))
                    .child(icon(*glyph).text_size(px(15.)).text_color(rgb(if active { ACCENT } else { MUTED })))
                    .child(name.to_string())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.rail = i;
                        match i {
                            0 => this.set_page(Page::Quick),
                            1 => this.set_page(Page::Switch),
                            _ => {}
                        }
                        cx.notify();
                    }))
            }))
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let page_now = self.page;
        let item = |id: &'static str, glyph: char, label: &'static str, page: Option<Page>| -> AnyElement {
            let active = page == Some(page_now);
            div()
                .id(id)
                .flex()
                .items_center()
                .gap_3()
                .px_3()
                .py(px(9.))
                .rounded_md()
                .text_size(px(15.))
                .text_color(rgb(if active { TEXT } else { 0xd6d7db }))
                .when(active, |d| d.bg(rgb(PANEL_HI)).font_weight(FontWeight::SEMIBOLD))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(PANEL_HI)))
                .child(icon(glyph).text_size(px(14.)).text_color(rgb(if active { ACCENT } else { MUTED })))
                .child(label)
                .when_some(page, |d, p| {
                    d.on_click(cx.listener(move |this, _, _, cx| {
                        this.set_page(p);
                        cx.notify();
                    }))
                })
                .into_any_element()
        };
        let heading =
            |t: &'static str| div().px_3().pt_5().pb_2().text_size(px(12.)).text_color(rgb(MUTED)).child(t).into_any_element();
        let (title, items): (&str, Vec<AnyElement>) = match self.rail {
            0 => (
                "Keyboard Configuration",
                vec![
                    heading("Keyboard configuration"),
                    item("s-quick", '\u{E945}', "Quick Settings", Some(Page::Quick)),
                    item("s-act", '\u{E9E9}', "Actuation Point", Some(Page::Actuation)),
                    item("s-rt", '\u{E895}', "Rapid Trigger", None),
                    item("s-rgb", '\u{E790}', "Lighting", Some(Page::Lighting)),
                    item("s-map", '\u{E765}', "Remap", None),
                    item("s-adv", '\u{E943}', "Advanced Keys", None),
                ],
            ),
            1 => (
                "Settings",
                vec![
                    heading("Keyboard settings"),
                    item("s-gen", '\u{E713}', "General Settings", None),
                    item("s-sw", '\u{E8AB}', "Switch Selector", Some(Page::Switch)),
                    item("s-bak", '\u{E74E}', "Backups", None),
                ],
            ),
            _ => ("Help", vec![heading("Guides")]),
        };
        let (status, sub) = match &self.conn {
            Some((p, he, true)) => (p.clone(), format!("Firmware HE {he}")),
            Some((p, he, false)) => (p.clone(), format!("HE {he} · read-only")),
            None => ("Not connected".to_string(), "Plug in the keyboard".to_string()),
        };
        let dot = match &self.conn {
            Some((_, _, true)) => OK,
            Some(_) => WARN,
            None => BAD,
        };
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(260.))
            .p_4()
            .m_3()
            .rounded_xl()
            .bg(rgb(PANEL))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_1()
                    .pb_3()
                    .child(div().text_size(px(16.)).font_weight(FontWeight::BOLD).child(title.to_string()))
                    .child(icon('\u{E89F}').text_size(px(13.)).text_color(rgb(MUTED))),
            )
            // device card (the reference has a device picker here; there is one model)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .p_3()
                    .rounded_lg()
                    .bg(rgb(PANEL_HI))
                    .child(
                        div()
                            .w(px(58.))
                            .h(px(22.))
                            .child(img(self.picture()).size_full().object_fit(ObjectFit::Contain)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .text_size(px(12.))
                                    .text_color(rgb(MUTED))
                                    .child(div().size(px(7.)).rounded_full().bg(rgb(dot)))
                                    .child(sub),
                            )
                            .child(div().text_size(px(16.)).font_weight(FontWeight::BOLD).child(status)),
                    ),
            )
            .children(items)
            .child(div().flex_1())
            .child(div().flex().justify_center().text_size(px(13.)).text_color(rgb(MUTED)).child("madctl 0.1 · GPUI spike"))
    }

    fn top_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .w_full()
            .h(px(76.))
            .rounded_xl()
            .bg(rgb(PANEL))
            .child(
                // left: what you are editing (the reference shows a profile here)
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .w(px(560.))
                    .px_5()
                    .rounded_l_xl()
                    .bg(rgb(0x26272c))
                    .child(
                        div()
                            .size(px(44.))
                            .rounded_full()
                            .border_2()
                            .border_color(rgb(ACCENT))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon('\u{E765}').text_size(px(18.))),
                    )
                    .child(div().text_size(px(16.)).font_weight(FontWeight::BOLD).child("MAD60 HE V2"))
                    .child(div().flex_1())
                    .child(div().text_size(px(13.)).text_color(rgb(MUTED)).child("Keyboard look"))
                    .child(
                        div()
                            .flex()
                            .p(px(3.))
                            .rounded_md()
                            .bg(rgb(0x18191b))
                            .children([("look-black", "Black", false), ("look-white", "White", true)].map(|(id, label, white)| {
                                let on = self.white == white;
                                div()
                                    .id(id)
                                    .px_3()
                                    .py(px(5.))
                                    .rounded_sm()
                                    .text_size(px(13.))
                                    .cursor_pointer()
                                    .when(on, |d| d.bg(rgb(ACCENT)).text_color(rgb(ON_ACCENT)).font_weight(FontWeight::SEMIBOLD))
                                    .when(!on, |d| d.text_color(rgb(MUTED)).hover(|s| s.text_color(rgb(TEXT))))
                                    .child(label)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.white = white;
                                        this.relight();
                                        cx.notify();
                                    }))
                            })),
                    ),
            )
            .child(div().w(px(1.)).my_3().bg(rgb(0x34353a)))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .justify_end()
                    .gap_5()
                    .px_5()
                    .child(icon('\u{E7A7}').text_size(px(16.)).text_color(rgb(FAINT)))
                    .child(icon('\u{E7A6}').text_size(px(16.)).text_color(rgb(FAINT)))
                    .child(
                        div()
                            .px_4()
                            .py(px(10.))
                            .rounded_md()
                            .bg(rgb(ACCENT))
                            .text_color(rgb(ON_ACCENT))
                            .font_weight(FontWeight::MEDIUM)
                            .child("Apply changes"),
                    ),
            )
    }

    /// The keyboard picture with a clickable key laid over each keycap.
    fn keyboard(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut keys = Vec::new();
        for row in 0..5u8 {
            let mut ks: Vec<usize> = (0..LAYOUT.len()).filter(|&k| LAYOUT[k].row == row).collect();
            ks.sort_by_key(|&k| LAYOUT[k].col);
            let mut x = 0.0;
            for k in ks {
                let w = pic_width(row, LAYOUT[k].col);
                keys.push(self.key(k, x, row as f32, w, cx));
                x += w;
            }
        }
        div()
            .relative()
            .flex_none()
            .w(px(PIC_W))
            .h(px(PIC_H))
            .child(img(self.picture()).absolute().top_0().left_0().size_full().object_fit(ObjectFit::Fill))
            .when_some(self.light.clone(), |d, l| d.child(img(l).absolute().top_0().left_0().size_full().object_fit(ObjectFit::Fill)))
            .children(keys)
    }

    fn key(&self, k: usize, x: f32, y: f32, w_units: f32, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let pk = &LAYOUT[k];
        let i = idx(k);
        let sel = self.selected.contains(&k);
        let inset = 3.0;
        // Dim the keycap art so labels read clearly; it still shows through.
        let (base, ink) = if self.white { (0xf6f6f8b8u32, 0x1c1d20u32) } else { (0x16171accu32, TEXT) };
        let mut fill: Hsla = rgba(base).into();
        let mut corner: Option<String> = None;
        let mut center: AnyElement = div().child(pk.label).into_any_element();
        match self.page {
            Page::Quick => {}
            Page::Lighting => {
                fill = gpui::transparent_black();
                center = div().into_any_element();
            }
            Page::Actuation => {
                corner = self.actuation.as_ref().map(|a| format!("{:.2}", a[i]));
                // live depth tints the key yellow while it's pressed
                if let Some(d) = self.live.as_ref().map(|l| l[i].depth).filter(|d| *d > 0.05) {
                    let mut c: Hsla = rgb(ACCENT).into();
                    c.a = (d / 4.0).clamp(0.25, 0.9);
                    fill = c;
                }
            }
            Page::Switch => {
                if let Some(t) = self.switch_types.as_ref().map(|t| t[i]) {
                    let travel = switches::get(t).map(|s| s.travel_max).unwrap_or(0.0);
                    center = div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(2.))
                        .child(switch_art(switch_color(t), 0.3))
                        .child(div().text_size(px(10.)).text_color(rgb(ink)).child(format!("{travel:.1} mm")))
                        .into_any_element();
                }
            }
        }
        if sel {
            fill = fill.blend(rgba(0xf3d66033).into());
        }
        div()
            .id(("key", k))
            .absolute()
            .left(px(PIC_X0 + x * PIC_UNIT + inset))
            .top(px(PIC_Y0 + y * PIC_UNIT + inset))
            .w(px(w_units * PIC_UNIT - 2.0 * inset))
            .h(px(PIC_UNIT - 2.0 * inset))
            .rounded_md()
            .bg(fill)
            .border_2()
            .border_color(if sel { rgb(ACCENT).into() } else { gpui::transparent_black() })
            .when(!sel, |d| d.hover(|s| s.border_color(rgb(0x8a8c93))))
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(13.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(rgb(ink))
            .child(center)
            .when_some(corner, |d, v| {
                d.child(div().absolute().top(px(2.)).left(px(5.)).text_size(px(10.)).text_color(rgb(if sel && !self.white { ACCENT } else { ink })).child(v))
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                    let add = !this.selected.contains(&k);
                    this.drag = Some(add);
                    if add {
                        this.selected.insert(k);
                    } else {
                        this.selected.remove(&k);
                    }
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| {
                if e.pressed_button != Some(MouseButton::Left) {
                    this.drag = None;
                    return;
                }
                let changed = match this.drag {
                    Some(true) => this.selected.insert(k),
                    Some(false) => this.selected.remove(&k),
                    None => false,
                };
                if changed {
                    cx.notify();
                }
            }))
    }

    fn selection_line(&self) -> impl IntoElement {
        let n = self.selected.len();
        let what = match self.page {
            Page::Switch => "YOUR SWITCHES",
            Page::Lighting => "COLOURS FOR SOME KEYS ONLY",
            _ => "ACTUATION POINT AND RAPID TRIGGER",
        };
        div()
            .text_size(px(14.))
            .font_weight(FontWeight::BOLD)
            .text_color(rgb(if n > 0 { ACCENT } else { 0xcfd0d4 }))
            .child(if n == 0 {
                format!("TO ADJUST {what}, PLEASE SELECT ONE OR MORE KEYS FIRST")
            } else {
                format!("{n} {} SELECTED", if n == 1 { "KEY" } else { "KEYS" })
            })
    }

    fn heading_row(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let n = self.selected.len();
        div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .child(div().text_size(px(26.)).font_weight(FontWeight::BOLD).child(self.page.title()))
            .when(self.page != Page::Quick, |d| d.child(help_dot()))
            .child(div().flex_1())
            .child(button("all", "Select all keys", true).on_click(cx.listener(|this, _, _, cx| {
                this.selected = (0..LAYOUT.len()).collect();
                cx.notify();
            })))
            .child(button("none", "Discard selection", n > 0).on_click(cx.listener(|this, _, _, cx| {
                this.selected.clear();
                cx.notify();
            })))
    }

    fn actuation_card(&self, title: &str, for_count: bool) -> gpui::Div {
        let on = !self.selected.is_empty();
        let vals = self.sel_values(&self.actuation);
        let v = same(&vals);
        let types = self.sel_values(&self.switch_types);
        let max = types.iter().filter_map(|&t| switches::get(t)).map(|s| s.travel_max).fold(f32::MAX, f32::min);
        let max = if max == f32::MAX { 4.0 } else { max };
        let color = same(&types).map(switch_color).unwrap_or(0x8d8f96);
        card()
            .child(card_title(title, !for_count, on))
            .child(body_text(
                if for_count {
                    "Choose how far a key has to go down before it counts as pressed."
                } else {
                    "Set how far down the selected keys go before they count as pressed."
                },
                on,
            ))
            .when(for_count && on, |d| {
                d.child(
                    div().pt_2().child(caps_label("CHANGING ACTUATION POINT FOR")).child(
                        div()
                            .text_size(px(15.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(ACCENT))
                            .child(format!("{} keys", self.selected.len())),
                    ),
                )
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_6()
                    .pt_3()
                    .child(div().when(!on, |d| d.opacity(0.4)).child(switch_art(color, 1.2)))
                    .child(div().flex_1())
                    .child(vslider(v.map(|v| v / max), on))
                    .child(number_box(if on { v } else { None }, on)),
            )
            .when(on, |d| d.child(div().text_size(px(12.)).text_color(rgb(MUTED)).child(format!("0.10 – {max:.2} mm for these keys"))))
    }

    fn rt_card(&self) -> gpui::Div {
        let on = !self.selected.is_empty();
        let rts = self.sel_values(&self.rt);
        let enabled = same(&rts.iter().map(|r| r.on).collect::<Vec<_>>());
        let split = rts.iter().any(|r| (r.press - r.release).abs() > 0.005);
        let press = same(&rts.iter().map(|r| r.press).collect::<Vec<_>>());
        let live = on && enabled == Some(true);
        card()
            .child(
                div()
                    .flex()
                    .items_center()
                    .child(card_title("Rapid Trigger", true, on))
                    .child(div().flex_1())
                    .child(toggle(enabled.unwrap_or(false), on)),
            )
            .child(body_text(
                "When on, a key presses again as soon as it starts moving down, and lets go as soon as it starts moving up.",
                on,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .pt_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(if on { TEXT } else { MUTED }))
                            .child("Separate press and release")
                            .child(help_dot()),
                    )
                    .child(div().flex_1())
                    .child(toggle(on && split, live)),
            )
            .child(div().pt_2().child(caps_label("SENSITIVITY")))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(hslider(press.map(|p| p / 2.0), live, 230.))
                    .child(number_box(if on { press } else { None }, live)),
            )
            .child(div().flex().w(px(230.)).justify_between().child(chip("HIGH")).child(chip("LOW")))
    }

    fn competitive_card(&self) -> gpui::Div {
        card()
            .child(div().flex().items_center().child(card_title("Competitive Mode", false, true)).child(div().flex_1()).child(toggle(false, true)))
            .child(body_text("Puts response speed first. Applies to the whole keyboard.", true))
            .child(div().flex().pt_2().child(badge("NOT YET VERIFIED")))
            .child(body_text("madctl hasn't write-tested this yet, so it asks before the first change.", false))
    }

    fn live_card(&self) -> gpui::Div {
        let on = !self.selected.is_empty();
        let mut c = card().child(card_title("Visual Feedback", false, true)).child(body_text(
            if on { "Press the selected keys to see how far down they go." } else { "Select keys, then press them to see how far down they go." },
            true,
        ));
        if let Some(l) = &self.live {
            for &k in self.selected.iter().take(6) {
                let d = l[idx(k)].depth;
                let act = self.actuation.as_ref().map(|a| a[idx(k)]).unwrap_or(0.0);
                let down = d >= act && d > 0.05;
                c = c.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .text_size(px(14.))
                        .child(div().w(px(36.)).font_weight(FontWeight::BOLD).child(LAYOUT[k].label))
                        .child(hslider(Some(d / 4.0), true, 220.))
                        .child(div().w(px(70.)).child(format!("{d:.2} mm")))
                        .when(down, |d| d.child(chip("PRESSED"))),
                );
            }
            c = c
                .child(div().flex_1())
                .child(div().text_size(px(12.)).text_color(rgb(FAINT)).child(format!("{} readings", self.live_frames)));
        }
        c
    }

    fn switch_cards(&self) -> gpui::Div {
        let on = !self.selected.is_empty();
        let types: BTreeSet<u8> = self.sel_values(&self.switch_types).into_iter().collect();
        let tile = |t: &switches::SwitchType, model: &str| {
            let fitted = on && types.contains(&t.id);
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_1()
                .w(px(150.))
                .py_3()
                .rounded_lg()
                .bg(rgb(PANEL_HI))
                .border_1()
                .border_color(rgb(if fitted { ACCENT } else { KEY_EDGE }))
                .child(switch_art(switch_color(t.id), 0.6))
                .child(div().pt_1().text_size(px(12.)).text_color(rgb(MUTED)).child(format!("Type {} · {:.1} mm", t.id, t.travel_max)))
                .child(div().text_size(px(13.)).text_color(rgb(TEXT)).child(model.to_string()))
        };
        let mut grid = div().flex().flex_wrap().gap_3();
        for t in switches::TYPES {
            let model = match t.id {
                3 => "Geonworks Raptor HE V2".to_string(),
                4 => "Factory 3.5 mm".to_string(),
                5 => "4 mm switches".to_string(),
                _ => switch_name(t),
            };
            grid = grid.child(tile(t, &model));
        }
        div()
            .flex()
            .gap_4()
            .w_full()
            .child(
                card()
                    .flex_grow()
                    .child(body_text(
                        "Select the keys you changed, then pick the switch that's in them. It sets how deep those keys can travel.",
                        true,
                    ))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .px_3()
                            .py(px(9.))
                            .rounded_md()
                            .bg(rgb(0x18191b))
                            .text_color(rgb(MUTED))
                            .text_size(px(14.))
                            .child(icon('\u{E721}').text_size(px(13.)))
                            .child("Search for a switch"),
                    )
                    .child(grid),
            )
            .child(
                card()
                    .flex_none()
                    .flex_basis(px(300.))
                    .w(px(300.))
                    .child(card_title("Then calibrate", false, true))
                    .child(body_text(
                        "After the new switch types are written, press each changed key all the way down once so the keyboard learns its range.",
                        true,
                    ))
                    .child(div().flex_1())
                    .child(
                        div()
                            .px_4()
                            .py(px(10.))
                            .rounded_md()
                            .bg(rgb(PANEL_HI))
                            .text_color(rgb(FAINT))
                            .flex()
                            .justify_center()
                            .child("Calibrate selected keys"),
                    ),
            )
    }

    fn cards(&self, cx: &mut Context<Self>) -> AnyElement {
        match self.page {
            Page::Quick => div()
                .flex()
                .gap_4()
                .w_full()
                .child(self.actuation_card("Actuation Point", false))
                .child(self.rt_card())
                .child(self.competitive_card())
                .into_any_element(),
            Page::Actuation => div()
                .flex()
                .gap_4()
                .w_full()
                .child(self.actuation_card("Set Actuation Point", true))
                .child(self.live_card())
                .into_any_element(),
            Page::Switch => self.switch_cards().into_any_element(),
            Page::Lighting => self.lighting_cards(cx).into_any_element(),
        }
    }
}

impl Spike {
    fn lighting_cards(&self, cx: &mut Context<Self>) -> gpui::Div {
        type Paint = fn(usize) -> [u8; 3];
        let swatches: [(&'static str, &'static str, Paint, u32); 6] = [
            ("sw-rainbow", "Rainbow", |k| hsv(LAYOUT[k].col as f32 / 14.0), 0xb05cff),
            ("sw-yellow", "Yellow", |_| [243, 214, 96], 0xf3d660),
            ("sw-red", "Red", |_| [255, 40, 40], 0xff2828),
            ("sw-cyan", "Cyan", |_| [40, 220, 255], 0x28dcff),
            ("sw-white", "White", |_| [255, 255, 255], 0xffffff),
            ("sw-off", "Off", |_| [0, 0, 0], 0x000000),
        ];
        let mut row = div().flex().flex_wrap().gap_3();
        for (id, label, f, chip_color) in swatches {
            row = row.child(
                div()
                    .id(id)
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .cursor_pointer()
                    .child(div().size(px(44.)).rounded_lg().bg(rgb(chip_color)).border_2().border_color(rgb(KEY_EDGE)).hover(|s| s.border_color(rgb(ACCENT))))
                    .child(div().text_size(px(12.)).text_color(rgb(MUTED)).child(label))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.paint(f);
                        cx.notify();
                    })),
            );
        }
        let li = self.light_info;
        let effect = li.and_then(|l| l.effect.info()).map(|i| i.web_label).unwrap_or("–");
        let stat = |k: &str, v: String| {
            div().flex().justify_between().text_size(px(14.)).child(div().text_color(rgb(MUTED)).child(k.to_string())).child(v)
        };
        div()
            .flex()
            .gap_4()
            .w_full()
            .child(
                card()
                    .child(card_title("Colours", false, true))
                    .child(body_text("Pick a colour for the selected keys, or for every key when none are selected.", true))
                    .child(row)
                    .child(div().flex_1())
                    .child(
                        div()
                            .id("from-kb")
                            .flex()
                            .justify_center()
                            .px_4()
                            .py(px(9.))
                            .rounded_md()
                            .bg(rgb(PANEL_HI))
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(PANEL_HOVER)))
                            .text_size(px(14.))
                            .child("Show the keyboard's own colours again")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.preview = None;
                                this.relight();
                                cx.notify();
                            })),
                    )
                    .child(div().text_size(px(12.)).text_color(rgb(FAINT)).child("Spike: colours here are a preview only, nothing is sent to the keyboard.")),
            )
            .child(
                card()
                    .child(card_title("Effect", false, true))
                    .child(body_text("What the keyboard is set to now.", true))
                    .child(stat("Effect", effect.to_string()))
                    .child(stat("Brightness", li.map(|l| format!("{} %", lighting::brightness_percent(l.brightness))).unwrap_or("–".into())))
                    .child(stat("Speed", li.map(|l| format!("{} %", lighting::speed_percent(l.speed))).unwrap_or("–".into())))
                    .child(stat(
                        "Main colour",
                        li.map(|l| format!("#{:02x}{:02x}{:02x}", l.color.r, l.color.g, l.color.b)).unwrap_or("–".into()),
                    ))
                    .child(body_text("Per-key colours show when the effect is Customization.", false)),
            )
    }
}

impl Render for Spike {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("root")
            .flex()
            .size_full()
            .bg(rgb(BG))
            .text_color(rgb(TEXT))
            .font_family("Segoe UI")
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.drag = None))
            .child(self.rail(cx))
            .child(self.sidebar(cx))
            .child(
                div().id("main").flex().flex_col().items_center().flex_1().min_w_0().overflow_y_scroll().child(
                    // centred content column, like the reference
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .flex_none()
                        .gap_5()
                        .w(px(1180.))
                        .px_2()
                        .py_3()
                        .child(self.top_bar(cx))
                        .child(self.keyboard(cx))
                        .child(self.selection_line())
                        .child(self.heading_row(cx))
                        .child(self.cards(cx)),
                ),
            )
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let page = match arg("--page").as_deref() {
        Some("actuation") => Page::Actuation,
        Some("switch") => Page::Switch,
        Some("lighting") => Page::Lighting,
        _ => Page::Quick,
    };
    let preselect = arg("--select").unwrap_or_default();
    let white = arg("--look").as_deref() == Some("white");

    Application::new().run(move |cx: &mut App| {
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(1600.), px(1040.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions { title: Some(SharedString::from("madctl — GPUI spike")), ..Default::default() }),
                ..Default::default()
            },
            move |_, cx| cx.new(|cx| Spike::new(cx, page, &preselect, white)),
        )
        .unwrap();
        cx.activate(true);
    });
}
