//! Small building blocks: buttons, toggles, cards, badges, shared layout kit, and switch picture.
//! They return plain elements; the page adds ids and click handlers.

use crate::fx;
use crate::theme::*;
use gpui::{BoxShadow, Div, FontWeight, Image, ImageFormat, ObjectFit, SharedString, Stateful, Svg, div, img, point, prelude::*, px, rgb, rgba, svg};
use std::sync::Arc;

fn drop_shadow(alpha: u32, y: f32, blur: f32) -> Vec<BoxShadow> {
    vec![BoxShadow { color: rgba(alpha).into(), offset: point(px(0.), px(y)), blur_radius: px(blur), spread_radius: px(0.) }]
}

/// An icon from assets/icons (pass a `glyph::` path), 18 px, muted colour.
pub fn icon(path: &'static str) -> Svg {
    svg().path(path).flex_none().size(px(18.)).text_color(rgb(MUTED))
}

pub fn button(id: &'static str, label: &str, enabled: bool) -> Stateful<Div> {
    let el = div()
        .id(id).flex().items_center().justify_center().gap_2().h(px(32.)).px_3().rounded_md()
        .border_1().border_color(rgb(if enabled { LINE } else { LINE_SUBTLE }))
        .text_size(px(13.)).font_weight(FontWeight::MEDIUM).text_color(rgb(if enabled { TEXT } else { FAINT }))
        .when(enabled, |d| d.cursor_pointer())
        .child(label.to_string());
    fx::hover_bg(el, id, Some(PANEL_HI), PANEL_HOVER, enabled)
}

/// Primary action button (Apply changes / Save).
pub fn primary(id: &'static str, label: &str, enabled: bool) -> Stateful<Div> {
    let el = div()
        .id(id).flex().items_center().justify_center().gap_2().h(px(34.)).px_4().rounded_md()
        .text_size(px(13.)).font_weight(FontWeight::SEMIBOLD)
        .when(!enabled, |d| d.border_1().border_color(rgb(LINE_SUBTLE)).text_color(rgb(FAINT)))
        .when(enabled, |d| d.text_color(rgb(on_accent())).cursor_pointer())
        .child(label.to_string());
    if enabled { fx::hover_bg(el, id, Some(accent()), accent_hover(), true) } else { el.bg(rgb(PANEL_HI)) }
}

pub fn help_dot() -> Div {
    div()
        .size(px(17.)).flex_none().rounded_full().bg(rgb(FIELD)).border_1().border_color(rgb(LINE))
        .text_color(rgb(MUTED)).text_size(px(10.5)).font_weight(FontWeight::SEMIBOLD)
        .flex().items_center().justify_center().child("?")
}

/// Sleek machined pill toggle. `None` = the selected keys differ (mixed state).
pub fn toggle(on: Option<bool>, enabled: bool) -> Div {
    let mixed = on.is_none();
    let on = on.unwrap_or(false);
    let knob = div()
        .size(px(16.)).flex_none().rounded_full().bg(rgb(if on { on_accent() } else { 0xd8dde6 }))
        .shadow(drop_shadow(0x00000059, 1.0, 3.0));
    div()
        .flex().flex_none().items_center().when(on, |d| d.justify_end()).when(mixed, |d| d.justify_between())
        .px(px(3.)).w(px(40.)).h(px(22.)).rounded_full().border_1()
        .border_color(if on { rgba(0x00000000) } else { rgb(LINE) })
        .bg(rgb(if on { accent() } else { FIELD }))
        .when(!enabled, |d| d.opacity(0.45))
        .child(knob)
        .when(mixed, |d| d.child(div().pr(px(2.)).child(icon(glyph::MINUS).size(px(11.)).text_color(rgb(MUTED)))))
}

pub fn card() -> Div {
    div()
        .flex().flex_col().gap_3().flex_1().min_w_0().min_h(px(0.)).p_5().rounded_xl()
        .bg(rgb(PANEL)).border_1().border_color(rgb(LINE))
        .shadow(drop_shadow(0x00000038, 2.0, 10.0))
}

pub fn card_title(t: &str, help: bool, enabled: bool) -> Div {
    div()
        .flex().items_center().gap_2().text_size(px(15.5)).font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(if enabled { TEXT } else { MUTED })).child(t.to_string())
        .when(help, |d| d.child(help_dot()))
}

pub fn body_text(t: &str, enabled: bool) -> Div {
    div().text_size(px(13.)).line_height(px(19.5)).text_color(rgb(if enabled { BODY } else { MUTED })).child(t.to_string())
}

pub fn small_text(t: impl Into<SharedString>) -> Div {
    div().text_size(px(12.)).line_height(px(17.)).text_color(rgb(MUTED)).child(t.into())
}

/// Tabular monospace text for numeric telemetry and measurements (mm, Hz, ms, %, hex).
pub fn mono_text(t: impl Into<SharedString>) -> Div {
    div().font_family(MONO_FONT).child(t.into())
}

/// Adds a crisp keyboard focus ring around interactive elements.
pub fn with_focus_ring(d: Stateful<Div>, focused: bool) -> Stateful<Div> {
    d.when(focused, |d| d.border_2().border_color(rgb(focus_ring_color())))
}

pub fn caps_label(t: &str) -> Div {
    div().text_size(px(10.5)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(MUTED)).child(t.to_string())
}

pub fn chip(t: &str) -> Div {
    div()
        .px(px(6.)).py(px(2.)).rounded_sm().bg(rgb(PANEL_HI)).border_1().border_color(rgb(LINE))
        .text_size(px(10.5)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(BODY)).child(t.to_string())
}

/// Compact semantic status pill (e.g. Connected, Verified, 70% Cap, Scope count).
pub fn status_pill(text: impl Into<SharedString>, fg: u32, bg: u32, border: u32) -> Div {
    div()
        .flex().flex_none().items_center().px_2().py(px(2.)).rounded_full()
        .bg(rgb(bg)).border_1().border_color(rgb(border))
        .text_size(px(11.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(fg)).whitespace_nowrap().child(text.into())
}

/// Key-value telemetry/specification row with hairline divider and monospace readout.
pub fn spec_row(label: &str, value: impl Into<SharedString>) -> Div {
    div()
        .flex().items_center().justify_between().gap_3().py(px(6.)).border_b_1().border_color(rgb(LINE_SUBTLE))
        .child(div().text_size(px(12.5)).text_color(rgb(MUTED)).child(label.to_string()))
        .child(div().font_family(MONO_FONT).text_size(px(12.5)).font_weight(FontWeight::MEDIUM).text_color(rgb(TEXT)).child(value.into()))
}

/// Machined 16 px tactile slider thumb with subtle elevation shadow.
pub fn slider_thumb(enabled: bool) -> Div {
    div()
        .size(px(16.)).flex_none().rounded_full().bg(rgb(if enabled { 0xf4f6fa } else { PANEL_HI }))
        .border_2().border_color(rgb(if enabled { accent() } else { LINE }))
        .shadow(drop_shadow(0x00000059, 1.0, 4.0))
}

#[allow(dead_code)]
pub fn badge(t: &str) -> Div {
    div()
        .flex_none().px(px(6.)).py(px(1.)).rounded_sm().bg(rgb(accent()))
        .text_size(px(10.)).font_weight(FontWeight::BOLD).text_color(rgb(on_accent())).child(t.to_string())
}

/// Compatibility stub retained so stock-mode pages compile cleanly without warning clutter.
#[allow(dead_code)]
pub fn unverified_badge() -> Div { div() }

pub fn info_box(text: &str) -> Div {
    div()
        .flex().items_start().gap_3().p_3().rounded_lg().bg(rgb(FIELD)).border_1().border_color(rgb(LINE_SUBTLE))
        .child(
            div()
                .size(px(18.)).mt(px(1.)).flex_none().rounded_full().border_1().border_color(rgb(MUTED))
                .flex().items_center().justify_center().text_size(px(11.)).font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(MUTED)).child("i"),
        )
        .child(div().flex_1().min_w_0().text_size(px(12.5)).line_height(px(19.)).text_color(rgb(BODY)).child(text.to_string()))
}

// ---------------------------------------------------------------- shared layout kit (internal)

/// Scoped layout primitives shared across `pages`, `advanced`, and `remap` without polluting `widgets::*`.
pub(crate) mod kit {
    use super::*;
    use gpui::{Bounds, Canvas, ElementId, Pixels, canvas};

    pub fn row() -> Div { div().flex().items_center() }
    pub fn col() -> Div { div().flex().flex_col() }
    pub fn icon_box(sz: f32) -> Div { div().size(px(sz)).flex_none().flex().items_center().justify_center() }
    pub fn dot(sz: f32, color: u32) -> Div { div().size(px(sz)).flex_none().rounded_full().bg(rgb(color)) }
    pub fn h_divider() -> Div { div().w_full().h(px(1.)).bg(rgb(LINE_SUBTLE)) }
    pub fn v_divider(h: f32) -> Div { div().w(px(1.)).h(px(h)).bg(rgb(LINE)) }

    pub fn inset_box() -> Div {
        col().p_3().rounded_lg().bg(rgb(FIELD)).border_1().border_color(rgb(LINE_SUBTLE))
    }

    pub fn panel_box() -> Div {
        col().gap_3().w_full().p_5().rounded_xl().bg(rgb(PANEL)).border_1().border_color(rgb(LINE))
    }

    pub fn txt(s: impl Into<SharedString>, size: f32, weight: FontWeight, color: u32) -> Div {
        div().text_size(px(size)).font_weight(weight).text_color(rgb(color)).child(s.into())
    }

    pub fn mono(s: impl Into<SharedString>, size: f32, weight: FontWeight, color: u32) -> Div {
        div().font_family(MONO_FONT).text_size(px(size)).font_weight(weight).text_color(rgb(color)).child(s.into())
    }

    pub fn plural(n: usize, singular: &'static str, plural: &'static str) -> &'static str {
        if n == 1 { singular } else { plural }
    }

    pub fn segmented_track() -> Div {
        div().flex().flex_none().p(px(3.)).rounded_md().bg(rgb(FIELD)).border_1().border_color(rgb(LINE_SUBTLE))
    }

    pub fn segmented_item(id: impl Into<ElementId>, hover_key: String, label: &'static str, on: bool) -> Stateful<Div> {
        let el = div()
            .id(id).px_3().py(px(5.)).rounded_sm().text_size(px(13.)).cursor_pointer()
            .when(on, |d| d.bg(rgb(accent())).text_color(rgb(on_accent())).font_weight(FontWeight::SEMIBOLD))
            .when(!on, |d| d.text_color(rgb(MUTED)).hover(|s| s.text_color(rgb(TEXT))))
            .child(label);
        if on { el } else { fx::hover_bg(el, hover_key, None, PANEL_HI, true) }
    }

    pub fn measure_bounds(on_bounds: impl Fn(Bounds<Pixels>) + 'static) -> Canvas<()> {
        canvas(move |b, _, _| on_bounds(b), |_, _, _, _| {}).absolute().size_full()
    }

    pub fn notice_row(bg: u32, border: u32, ic: &'static str, ic_col: u32, txt_col: u32, text: impl Into<SharedString>) -> Div {
        row()
            .gap_3().w_full().px_4().py(px(10.)).rounded_lg().bg(rgb(bg)).border_1().border_color(rgb(border))
            .child(icon(ic).size(px(16.)).text_color(rgb(ic_col)))
            .child(div().flex_1().min_w_0().text_size(px(12.5)).text_color(rgb(txt_col)).child(text.into()))
    }
}

// ---------------------------------------------------------------- switch picture

/// MADLIONS's own switch pictures from their web driver (hub.f.gg,
/// `/images/axis-body/<model>/shaft1-3.webp`), see assets/README.md.
pub struct SwitchArt {
    pub models: Vec<[Arc<Image>; 3]>,
}

macro_rules! layers {
    ($m:literal) => {
        [
            include_bytes!(concat!("../../../assets/switches/", $m, "/shaft1.webp")).as_slice(),
            include_bytes!(concat!("../../../assets/switches/", $m, "/shaft2.webp")).as_slice(),
            include_bytes!(concat!("../../../assets/switches/", $m, "/shaft3.webp")).as_slice(),
        ]
    };
}

const MODELS: [[&[u8]; 3]; 4] =
    [layers!("magneto-gaming"), layers!("magnetic-jade"), layers!("magnetic-amber"), layers!("magnetic-amber-pro")];

const WEB_W: f32 = 136.0;
const PIC_RATIO: f32 = 356.0 / 272.0;

impl SwitchArt {
    pub fn load() -> Self {
        let models = MODELS
            .iter()
            .map(|m| m.map(|bytes| Arc::new(Image::from_bytes(ImageFormat::Webp, bytes.to_vec()))))
            .collect();
        Self { models }
    }

    fn model(switch_type: u8) -> usize {
        match switch_type { 3 => 1, 5 => 2, 6 => 3, _ => 0 }
    }

    /// The switch, `w` px wide, with the stem pushed down `depth_mm`.
    pub fn picture(&self, switch_type: u8, w: f32, depth_mm: f32) -> Div {
        let [housing, stem, inner] = &self.models[Self::model(switch_type)];
        let h = w * PIC_RATIO;
        let top = depth_mm.clamp(0.0, 4.2) * 10.0 * (w / WEB_W);
        let layer = |im: &Arc<Image>| img(im.clone()).absolute().left_0().w(px(w)).h(px(h)).object_fit(ObjectFit::Contain);
        div()
            .relative().flex_none().w(px(w)).h(px(h))
            .child(layer(inner).top_0())
            .child(layer(stem).top(px(top)))
            .child(layer(housing).top_0())
    }
}
