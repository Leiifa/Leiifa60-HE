//! Window layout (rail, sidebar, top bar, toasts, dialog) and the pages.
//! Kept as short as the reference: only what the MAD60 HE V2 really has.

use crate::fx::{self, lerp};
use crate::help::{GUIDES, Topic};
use crate::theme::*;
use crate::widgets::kit::*;
use crate::widgets::*;
use crate::{
    APP_DESCRIPTION, APP_NAME, APP_VERSION, BackupKind, ColorPart, ColorTarget, Dialog, Field, FocusArea, KeyGroup,
    Leiifa, LibhmkDragPayload, LightMenu, PROFILE_ICONS, Page, Val, hsv_to_rgb, keyboard, stock_backup_summary,
};
use gpui::{
    AnimationExt, AnyElement, BoxShadow, ColorSpace, Context, Div, FontWeight, Length, MouseButton, MouseDownEvent,
    Rgba, SharedString, Stateful, div, linear_color_stop, linear_gradient, point, prelude::*, px, relative, rgb, rgba,
};
use madctl::features::keymap::LAYOUT;
use madctl::features::lighting::{self, BRIGHTNESS_WARN_PERCENT, EFFECTS, Effect, PRESET_COLORS, Rgb};
use madctl::iap::{self, FirmwareSlot, GITHUB_RELEASES_URL, UsbMode};
use madctl::proto;
use madctl::switches;

type Cx<'a> = Context<'a, Leiifa>;

/// Below this window width the sidebar turns into its compact (icons-only) form.
pub const FULL_SIDEBAR_MIN_W: f32 = 1440.0;
/// Below this the page can't fit even with the compact sidebar.
pub const MIN_W: f32 = 960.0;
pub const MIN_H: f32 = 540.0;
const COL_MAX: f32 = 1180.0;
const RAIL_W: f32 = 56.0;

fn hmk_rate_label(app: &Leiifa) -> Option<&'static str> {
    app.libhmk.as_ref().map(|s| if s.options.high_polling_rate_enabled { "8 kHz" } else { "1 kHz" })
}

fn is_allowed_external_url(url: &str) -> bool {
    (url.starts_with("https://github.com/") || url.starts_with("https://ko-fi.com/"))
        && !url.chars().any(|c| c.is_control() || c.is_whitespace())
}

#[cfg(windows)]
fn shell_open_target(target: &str) -> Result<(), String> {
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};

    const SW_SHOWNORMAL: i32 = 1;
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteW(
            hwnd: *mut c_void,
            lp_operation: *const u16,
            lp_file: *const u16,
            lp_parameters: *const u16,
            lp_directory: *const u16,
            n_show_cmd: i32,
        ) -> isize;
    }

    let op: Vec<u16> = "open\0".encode_utf16().collect();
    let tgt: Vec<u16> = target.encode_utf16().chain(std::iter::once(0)).collect();
    let ret = unsafe { ShellExecuteW(null_mut(), op.as_ptr(), tgt.as_ptr(), null(), null(), SW_SHOWNORMAL) };
    if ret > 32 {
        Ok(())
    } else {
        Err(format!("ShellExecuteW failed (code {ret})"))
    }
}

#[cfg(not(windows))]
fn shell_open_target(_target: &str) -> Result<(), String> {
    Err("Opening external links is only supported on Windows".into())
}

fn open_external_url(this: &mut Leiifa, label: &str, url: &str, cx: &mut Cx) {
    if !is_allowed_external_url(url) {
        this.toast(true, format!("Refused to open {label}"), vec!["Blocked untrusted or malformed external URL.".into()], cx);
        cx.notify();
        return;
    }
    if let Err(e) = shell_open_target(url) {
        this.toast(true, format!("Could not open {label}"), vec![e], cx);
        cx.notify();
    }
}

fn format_thousands(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{},{:03},{:03}", n / 1_000_000, (n / 1_000) % 1_000, n % 1_000)
    } else if n >= 1_000 {
        format!("{},{:03}", n / 1_000, n % 1_000)
    } else {
        n.to_string()
    }
}

pub fn root(app: &mut Leiifa, cx: &mut Cx, width: f32, height: f32) -> Stateful<Div> {
    let shell = div().id("root").relative().flex().size_full().bg(rgb(BG)).text_color(rgb(TEXT)).font_family(FONT);
    if app.page.has_keyboard() && (width < MIN_W || height < MIN_H) {
        return shell.child(too_small(app));
    }
    let forced = width < FULL_SIDEBAR_MIN_W;
    let compact = forced || !app.sidebar_open;
    let overlay = forced && app.sidebar_overlay;
    let content_w = (width - RAIL_W - sidebar_outer_w(compact) - 40.0).clamp(520.0, COL_MAX);
    let banner_list = banners(app, cx);
    let sticky_hdr = col().flex_none().w_full().child(top_bar(app, cx)).when(!banner_list.is_empty(), |d| {
        d.child(col().items_center().w_full().px_5().pt_3().child(col().gap_2().w_full().max_w(px(COL_MAX)).children(banner_list)))
    });
    let scroll_pane = col()
        .id("main").items_center().flex_1().min_h_0().w_full().overflow_y_scroll()
        .child(col().items_center().flex_none().gap_3().w_full().max_w(px(COL_MAX)).px_5().pt_4().pb_6().child(page(app, cx, compact, content_w, height)));
    let main = col().flex_1().min_w_0().h_full().child(sticky_hdr).child(scroll_pane);
    let target = sidebar_outer_w(compact);
    let from = if app.sb_anim == 0 { target } else { app.sb_from };
    let side = div().flex().flex_none().h_full().overflow_hidden().child(sidebar(app, cx, compact, forced, false)).with_animation(
        ("sb-w", app.sb_anim),
        fx::anim(fx::MOVE_MS),
        move |d, t| {
            let d = d.w(px(lerp(from, target, t)));
            if target > from { d.opacity(lerp(0.35, 1.0, t)) } else { d }
        },
    );
    let (ov, dlg, vw, vh) = (app.ov_anim, app.dlg_anim, width, height);
    shell
        .child(rail(app, cx))
        .child(side)
        .child(main)
        .when(overlay, |d| {
            d.child(
                div()
                    .id("sb-overlay-bg").absolute().top_0().bottom_0().left(px(RAIL_W)).right_0().bg(rgba(0x00000066))
                    .on_click(cx.listener(|this, _, _, cx| { this.sidebar_overlay = false; cx.notify(); }))
                    .with_animation(("ov-bg", ov), fx::anim(fx::MOVE_MS), |d, t| d.opacity(t)),
            )
            .child(
                div().absolute().top_0().bottom_0().left(px(RAIL_W)).w(px(sidebar_outer_w(false))).overflow_hidden().flex().child(
                    div().relative().flex().h_full().child(sidebar(app, cx, false, true, true))
                        .with_animation(("ov-sb", ov), fx::anim(fx::MOVE_MS), |d, t| d.left(px(lerp(-sidebar_outer_w(false), 0.0, t)))),
                ),
            )
        })
        .child(toasts(app, cx))
        .when_some(app.dialog, |d, kind| {
            let modal = match kind {
                Dialog::Review => review_dialog(app, cx),
                Dialog::CustomReview => custom_review_dialog(app, cx),
                Dialog::Calibrate => calibrate_dialog(app, cx),
                Dialog::FlashFirmware => flash_firmware_dialog(app, cx),
            };
            d.child(modal.with_animation(("dlg", dlg), fx::anim(fx::MOVE_MS), dialog_in))
        })
        .children(light_dropdown_overlay(app, cx, vw, vh))
        .children(crate::libhmk_ui::preset_dropdown_overlay(app, cx, vw, vh))
        .children(crate::libhmk_ui::profile_dropdown_overlay(app, cx, vw, vh))
        .children(compact_tooltip_overlay(app, compact && !overlay, vw, vh))
        .children(help_popover(app, vw, vh))
        .children(drag_ghost_overlay(app))
}

fn compact_tooltip_overlay(app: &Leiifa, show: bool, vw: f32, vh: f32) -> Option<AnyElement> {
    if !show { return None; }
    let label = app.compact_tooltip?;
    let b = app.compact_nav_bounds.borrow().get(label).copied()?;
    let left = (f32::from(b.origin.x) + f32::from(b.size.width) + 12.0).min((vw - 180.0).max(8.0));
    let top = (f32::from(b.origin.y) + (f32::from(b.size.height) - 30.0) * 0.5).clamp(8.0, (vh - 38.0).max(8.0));
    Some(
        row()
            .id("compact-tt").absolute().left(px(left)).top(px(top)).h(px(30.)).px_3().rounded_md()
            .bg(rgb(PANEL_HI)).border_1().border_color(rgb(LINE)).shadow_lg()
            .text_size(px(12.5)).font_weight(FontWeight::MEDIUM).text_color(rgb(TEXT)).whitespace_nowrap()
            .child(label).into_any_element(),
    )
}

fn drag_ghost_overlay(app: &Leiifa) -> Option<AnyElement> {
    if !app.libhmk_drag_active { return None; }
    let (payload, pos) = (app.libhmk_drag_payload?, app.libhmk_drag_pos?);
    let label = match payload {
        LibhmkDragPayload::Keycode(code) => madctl::libhmk::kc_name(code),
        LibhmkDragPayload::Gamepad(btn) => madctl::libhmk::gamepad_btn_name(btn),
    };
    Some(
        div()
            .absolute().left(px(f32::from(pos.x) + 14.0)).top(px(f32::from(pos.y) + 14.0)).px_3().py(px(6.)).rounded_md()
            .bg(rgb(accent())).text_color(rgb(on_accent())).text_size(px(12.5)).font_weight(FontWeight::BOLD).shadow_lg()
            .child(label).into_any_element(),
    )
}

fn dialog_in(d: Stateful<Div>, t: f32) -> Stateful<Div> { d.opacity(t).pt(px(lerp(24.0, 0.0, t))) }

/// Flush sidebar width in compact (icon-only) vs full mode.
pub fn sidebar_outer_w(compact: bool) -> f32 { if compact { 64.0 } else { 232.0 } }

// ---------------------------------------------------------------- "?" popovers

fn page_topic(p: Page, is_libhmk: bool) -> Option<Topic> {
    Some(match p {
        Page::Actuation => Topic::Actuation,
        Page::Rapid => Topic::RapidTrigger,
        Page::Switch => if is_libhmk { Topic::CustomCalibration } else { Topic::SwitchSelector },
        Page::Lighting => if is_libhmk { Topic::LayeredRgb } else { Topic::Lighting },
        Page::Remap => Topic::Remap,
        Page::Advanced => Topic::Advanced,
        Page::Backups => Topic::Backups,
        _ => return None,
    })
}

/// A "?" icon. Hover shows its explanation; click pins it open (click outside or Esc closes it).
pub fn help(app: &Leiifa, cx: &mut Cx, topic: Topic, slot: u8) -> Stateful<Div> {
    let key = (topic, slot);
    let store = app.help_bounds.clone();
    let pinned = app.help_pinned == Some(key);
    let open = pinned || app.help_hover == Some(key);
    icon_box(17.0)
        .id(("help", topic.n() * 4 + slot as usize)).relative().rounded_full()
        .bg(rgb(if pinned { accent() } else if open { PANEL_HI } else { FIELD }))
        .border_1().border_color(rgb(if open { accent() } else { LINE }))
        .text_color(rgb(if pinned { on_accent() } else if open { accent() } else { MUTED }))
        .text_size(px(10.5)).font_weight(FontWeight::SEMIBOLD).cursor_pointer().child("?")
        .child(measure_bounds(move |b| { store.borrow_mut().insert(key, b); }))
        .on_hover(cx.listener(move |this, on: &bool, _, cx| {
            if *on {
                if this.help_hover != Some(key) && this.help_pinned != Some(key) { this.help_anim += 1; }
                this.help_hover = Some(key);
            } else if this.help_hover == Some(key) {
                this.help_hover = None;
            }
            cx.notify();
        }))
        .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            this.help_pinned = if this.help_pinned == Some(key) { None } else { Some(key) };
            cx.notify();
        }))
}

fn help_popover(app: &Leiifa, vw: f32, vh: f32) -> Option<AnyElement> {
    let key = app.help_pinned.or(app.help_hover)?;
    let b = app.help_bounds.borrow().get(&key).copied()?;
    let h = key.0.help();
    let _ = h.unverified;
    let pinned = app.help_pinned == Some(key);
    const W: f32 = 332.0;
    const M: f32 = 8.0;
    let (bx, by, bw, bh) = (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
    let est = app.help_h.get().max(96.0);
    let mut left = bx - 12.0;
    if left + W > vw - M { left = bx + bw - W + 12.0; }
    let left = left.clamp(M, (vw - W - M).max(M));
    let below = by + bh + 8.0;
    let top = if below + est > vh - M { (by - 8.0 - est).max(M) } else { below };
    let measure = app.help_h.clone();
    let panel = col()
        .id("help-pop").absolute().left(px(left)).top(px(top)).w(px(W)).gap(px(10.)).p_4().rounded_xl()
        .bg(rgb(PANEL_HI)).border_1().border_color(rgb(LINE))
        .shadow(vec![
            BoxShadow { color: rgba(0x0000007a).into(), offset: point(px(0.), px(10.)), blur_radius: px(28.), spread_radius: px(-4.) },
            BoxShadow { color: rgba(0x00000040).into(), offset: point(px(0.), px(2.)), blur_radius: px(6.), spread_radius: px(0.) },
        ])
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(measure_bounds(move |b| measure.set(f32::from(b.size.height))))
        .child(
            row().gap_2()
                .child(icon(glyph::INFO).size(px(14.)).text_color(rgb(accent())))
                .child(txt(h.title, 14.0, FontWeight::SEMIBOLD, TEXT).flex_1().min_w_0())
                .when(pinned, |d| d.child(chip("Esc"))),
        )
        .child(h_divider())
        .child(col().gap(px(6.)).children(h.text.iter().map(|t| txt(*t, 12.5, FontWeight::NORMAL, BODY).line_height(px(19.)))));
    Some(panel.with_animation(("help-pop", app.help_anim), fx::anim(120), |d, t| d.opacity(t)).into_any_element())
}

fn too_small(app: &Leiifa) -> impl IntoElement {
    col().flex_1().items_center().justify_center().gap_4().p_6()
        .child(
            col().items_center().w(px(150.)).rounded_lg().border_2().border_color(rgb(MUTED))
                .child(div().flex().gap(px(4.)).w_full().px_2().py(px(6.)).border_b_2().border_color(rgb(MUTED))
                    .children((0..3).map(|_| div().size(px(7.)).rounded_full().border_1().border_color(rgb(MUTED)))))
                .child(div().py_3().child(app.art.picture(madctl::features::performance::MODEL_SWITCH_TYPE, 90.0, 0.0))),
        )
        .child(txt(format!("Your window is too small for {APP_NAME}"), 22.0, FontWeight::BOLD, TEXT))
        .child(body_text("Please make the window bigger, or move it to a larger screen.", true))
}

// ---------------------------------------------------------------- rail + sidebar

fn rail(app: &Leiifa, cx: &mut Cx) -> impl IntoElement {
    let items = [(glyph::KEYBOARD, "Keys", Page::Quick), (glyph::SETTINGS, "Setup", Page::General), (glyph::HELP, "Help", Page::Help)];
    let now = app.page.rail();
    col()
        .flex_none().items_center().gap_1().w(px(RAIL_W)).h_full().py_3().bg(rgb(RAIL)).border_r_1().border_color(rgb(LINE_SUBTLE))
        .child(icon_box(34.0).mb_4().rounded_lg().bg(rgb(PANEL)).border_1().border_color(rgb(LINE)).child(icon(glyph::LEIIFA_MARK).size(px(22.)).text_color(rgb(accent()))))
        .children(items.into_iter().enumerate().map(|(i, (g, name, target))| {
            let active = now == i;
            let el = col()
                .id(("rail", i)).w(px(44.)).py(px(7.)).rounded_md().border_1()
                .border_color(if active { rgb(LINE).into() } else { gpui::transparent_black() })
                .items_center().gap(px(3.)).text_size(px(10.))
                .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                .whitespace_nowrap().cursor_pointer().text_color(rgb(if active { TEXT } else { MUTED }))
                .child(icon(g).size(px(18.)).text_color(rgb(if active { accent() } else { MUTED })))
                .child(name)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.page.rail() != i { this.set_page(target); }
                    cx.notify();
                }))
                .map(|d| if active { d.bg(rgb(PANEL_HI)) } else { fx::hover_bg(d, format!("rail{i}"), None, PANEL_HI, true) });
            with_focus_ring(el, app.focus_area == Some(FocusArea::Rail(i)))
        }))
}

struct NavItem { id: &'static str, icon: &'static str, label: &'static str, page: Page }

const NAV_KEYBOARD: &[NavItem] = &[
    NavItem { id: "s-quick", icon: glyph::QUICK, label: "Quick settings", page: Page::Quick },
    NavItem { id: "s-act", icon: glyph::ACTUATION, label: "Actuation point", page: Page::Actuation },
    NavItem { id: "s-rt", icon: glyph::RAPID, label: "Rapid Trigger", page: Page::Rapid },
    NavItem { id: "s-rgb", icon: glyph::LIGHT, label: "Lighting", page: Page::Lighting },
    NavItem { id: "s-map", icon: glyph::REMAP, label: "Remap", page: Page::Remap },
    NavItem { id: "s-adv", icon: glyph::ADVANCED, label: "Advanced keys", page: Page::Advanced },
];
const NAV_SETTINGS: &[NavItem] = &[
    NavItem { id: "s-gen", icon: glyph::GENERAL, label: "General settings", page: Page::General },
    NavItem { id: "s-sw", icon: glyph::SWITCH, label: "Switch selector", page: Page::Switch },
    NavItem { id: "s-bak", icon: glyph::BACKUP, label: "Backups", page: Page::Backups },
];
const NAV_HELP: &[NavItem] = &[NavItem { id: "s-about", icon: glyph::INFO, label: "About", page: Page::Help }];

pub fn nav_index(p: Page) -> usize { nav_items(p.rail()).2.iter().position(|it| it.page == p).unwrap_or(0) }

fn nav_items(rail: usize) -> (&'static str, &'static str, &'static [NavItem]) {
    match rail {
        0 => ("Keyboard setup", "Pages", NAV_KEYBOARD),
        1 => ("Settings", "Keyboard settings", NAV_SETTINGS),
        _ => ("Help", "Help", NAV_HELP),
    }
}

pub fn sidebar(app: &Leiifa, cx: &mut Cx, compact: bool, forced: bool, overlay: bool) -> Stateful<Div> {
    let now = app.page;
    let (title, heading, items) = nav_items(now.rail());
    let c = &app.conn;
    let (dot_col, pill_bg, pill_border, sub) = if c.usb_mode == UsbMode::CustomLibhmk {
        match hmk_rate_label(app) {
            Some(rate) => (OK, OK_BG, OK_BORDER, format!("● LeiifaMLv2 · {rate}")),
            None if app.libhmk_fetch_failed => (WARN, WARN_BG, WARN_BORDER, "● LeiifaMLv2 · Read failed".into()),
            None => (OK, OK_BG, OK_BORDER, "● LeiifaMLv2 · Reading...".into()),
        }
    } else if c.usb_mode == UsbMode::DuckBreadIap {
        (WARN, WARN_BG, WARN_BORDER, "● Update mode".into())
    } else if !c.connected {
        (BAD, BAD_BG, BAD_BORDER, "● Disconnected".into())
    } else if c.unverified() {
        (WARN, WARN_BG, WARN_BORDER, format!("● Stock HE {} · read-only", c.he_version))
    } else {
        (OK, OK_BG, OK_BORDER, format!("● Stock HE {}", c.he_version))
    };
    let toggle_id = if overlay { "sb-toggle-ov" } else { "sb-toggle" };
    let toggle_btn = fx::hover_bg(
        icon_box(28.0)
            .id(toggle_id).rounded_md().cursor_pointer()
            .child(icon(if compact { glyph::EXPAND } else { glyph::COLLAPSE }).size(px(18.)).text_color(rgb(MUTED)))
            .on_click(cx.listener(move |this, _, _, cx| {
                if compact {
                    if forced { this.sidebar_overlay = true; this.ov_anim += 1; }
                    else { this.sb_from = sidebar_outer_w(true); this.sb_anim += 1; this.sidebar_open = true; }
                    this.compact_tooltip = None;
                } else if overlay {
                    this.sidebar_overlay = false;
                } else {
                    this.sb_from = sidebar_outer_w(false); this.sb_anim += 1; this.sidebar_open = false;
                }
                cx.notify();
            })),
        toggle_id,
        None,
        PANEL_HI,
        true,
    );
    const ROW_H: f32 = 36.0;
    let gap = if compact { 4.0 } else { 2.0 };
    let active_idx = items.iter().position(|it| it.page == now);
    let row_els: Vec<AnyElement> = items.iter().enumerate().map(|(idx, it)| {
        let (active, page, dirty) = (it.page == now, it.page, app.page_is_dirty(it.page));
        let focused = !overlay && app.focus_area == Some(FocusArea::Sidebar(idx));
        let row_key = format!("{}{}", it.id, if overlay { "-ov" } else { "" });
        let (tt_label, tt_bounds) = (it.label, app.compact_nav_bounds.clone());
        let r = row()
            .id(SharedString::from(row_key.clone())).relative().h(px(ROW_H)).rounded_md().cursor_pointer()
            .map(|d| if compact { d.justify_center().w(px(40.)) } else {
                d.gap(px(10.)).px(px(10.)).text_size(px(13.5)).text_color(rgb(if active { TEXT } else { BODY }))
                    .when(active, |d| d.font_weight(FontWeight::SEMIBOLD))
            })
            .child(icon(it.icon).size(px(if compact { 18. } else { 17. })).text_color(rgb(if active { accent() } else { MUTED })))
            .when(!compact, |d| d.child(div().flex_1().min_w_0().whitespace_nowrap().overflow_hidden().child(it.label)).when(dirty, |d| d.child(dot(6.0, accent()))))
            .when(compact && dirty, |d| d.child(dot(6.0, accent()).absolute().top(px(5.)).right(px(5.))))
            .when(compact && !overlay, |d| {
                d.child(measure_bounds(move |b| { tt_bounds.borrow_mut().insert(tt_label, b); }))
                    .on_hover(cx.listener(move |this, on: &bool, _, cx| {
                        if *on { this.compact_tooltip = Some(tt_label); }
                        else if this.compact_tooltip == Some(tt_label) { this.compact_tooltip = None; }
                        cx.notify();
                    }))
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.set_page(page);
                this.sidebar_overlay = false;
                this.compact_tooltip = None;
                cx.notify();
            }));
        with_focus_ring(fx::hover_bg(r, row_key, None, PANEL_HI, !active), focused).into_any_element()
    }).collect();
    let highlight: Option<AnyElement> = active_idx.map(|to| {
        let to_y = to as f32 * (ROW_H + gap);
        let hl = div().absolute().left_0().right_0().h(px(ROW_H)).rounded_md().bg(rgb(PANEL_HI)).border_1().border_color(rgb(LINE));
        match app.nav_from {
            Some(from) if from != to => {
                let from_y = from as f32 * (ROW_H + gap);
                hl.with_animation((if overlay { "nav-hl-ov" } else { "nav-hl" }, app.nav_anim), fx::anim(fx::MOVE_MS), move |d, t| d.top(px(lerp(from_y, to_y, t))))
                    .into_any_element()
            }
            _ => hl.top(px(to_y)).into_any_element(),
        }
    });
    let rows = col().relative().gap(px(gap)).when(!compact, |d| d.w_full()).children(highlight).children(row_els);
    let base = col()
        .id(if overlay { "sidebar-ov" } else { "sidebar" }).flex_none().h_full().bg(rgb(SURFACE_CHROME))
        .border_r_1().border_color(rgb(if overlay { LINE } else { LINE_SUBTLE }));
    if compact {
        return base
            .w(px(64.)).items_center().py_3().gap_1()
            .child(toggle_btn)
            .child(div().relative().my_2().p(px(6.)).rounded_lg().bg(rgb(PANEL)).border_1().border_color(rgb(LINE)).child(mini_keyboard(app.white)).child(dot(6.0, dot_col).absolute().top(px(3.)).right(px(3.))))
            .child(rows)
            .child(div().flex_1())
            .child(mono(format!("v{APP_VERSION}"), 10.5, FontWeight::NORMAL, FAINT));
    }
    base.w(px(232.)).p_3().when(overlay, |d| d.shadow_lg())
        .child(row().justify_between().pl_1().pb_3().child(txt(title, 13.5, FontWeight::SEMIBOLD, TEXT)).child(toggle_btn))
        .child(
            col().gap(px(8.)).p_3().rounded_lg().bg(rgb(PANEL)).border_1().border_color(rgb(LINE))
                .child(
                    row().gap(px(10.)).child(mini_keyboard(app.white)).child(
                        col().min_w_0()
                            .child(txt("MAD60 HE V2", 13.5, FontWeight::SEMIBOLD, TEXT).whitespace_nowrap())
                            .child(txt("60% Hall Effect", 11.0, FontWeight::NORMAL, MUTED).whitespace_nowrap()),
                    ),
                )
                .child(div().flex().child(status_pill(sub, dot_col, pill_bg, pill_border))),
        )
        .child(caps_label(&heading.to_ascii_uppercase()).px_2().pt_4().pb(px(6.)))
        .child(rows)
        .child(div().flex_1())
        .child(
            row()
                .justify_between()
                .gap_2()
                .pt_3()
                .border_t_1()
                .border_color(rgb(LINE_SUBTLE))
                .child(mono(format!("{APP_NAME} v{APP_VERSION}"), 11.0, FontWeight::NORMAL, FAINT).whitespace_nowrap())
                .child(
                    div()
                        .id("sidebar-kofi")
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .px_2()
                        .py(px(2.))
                        .rounded_md()
                        .bg(rgb(PANEL))
                        .border_1()
                        .border_color(rgb(LINE_SUBTLE))
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(BODY))
                        .cursor_pointer()
                        .hover(|s| s.border_color(rgb(accent())).text_color(rgb(accent())))
                        .child("Ko-fi ↗")
                        .on_click(cx.listener(|this, _, _, cx| {
                            open_external_url(this, "Ko-fi", "https://ko-fi.com/leiifa", cx);
                        })),
                ),
        )
}

fn mini_keyboard(white: bool) -> Div {
    let (case, key) = if white { (0xe9e9ec, 0xc4c5cb) } else { (0x2a2b2f, 0x45464c) };
    col().gap(px(1.)).p(px(3.)).rounded_sm().bg(rgb(case))
        .children((0..4).map(|_| div().flex().gap(px(1.)).children((0..10).map(|_| div().w(px(4.)).h(px(3.)).bg(rgb(key))))))
}

// ---------------------------------------------------------------- top bar

#[allow(clippy::too_many_arguments)]
fn toolbar_actions(
    count: usize,
    changes_id: &'static str,
    revert_id: &'static str,
    undo_id: &'static str,
    redo_id: &'static str,
    primary_id: &'static str,
    primary_label: &'static str,
    revert_enabled: bool,
    undo_on: bool,
    redo_on: bool,
    primary_on: bool,
    primary_focused: bool,
    on_changes: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
    on_revert: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
    on_undo: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
    on_redo: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
    on_primary: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> Div {
    let icon_btn = |id: &'static str, g: &'static str, enabled: bool| {
        icon_box(30.0)
            .id(id).rounded_md().border_1().border_color(gpui::transparent_black())
            .when(enabled, |d| d.cursor_pointer().hover(|s| s.bg(rgb(PANEL_HI)).border_color(rgb(LINE))))
            .child(icon(g).size(px(16.)).text_color(rgb(if enabled { TEXT } else { FAINT })))
    };
    row()
        .flex_none().justify_end().gap_2()
        .when(count > 0, |d| {
            d.child(
                row()
                    .id(changes_id).gap(px(6.)).px(px(9.)).py(px(4.)).rounded_full()
                    .bg(rgb(WARN_BG)).border_1().border_color(rgb(WARN_BORDER)).cursor_pointer().hover(|s| s.border_color(rgb(WARN)))
                    .text_size(px(11.5)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(WARN))
                    .child(dot(6.0, WARN))
                    .child(format!("{count} unsaved {}", plural(count, "change", "changes")))
                    .on_click(on_changes),
            )
            .child(
                div()
                    .id(revert_id).px_2().py(px(5.)).rounded_md()
                    .when(revert_enabled, |d| d.cursor_pointer().hover(|s| s.text_color(rgb(TEXT)).bg(rgb(PANEL_HI))))
                    .text_size(px(12.5)).font_weight(FontWeight::MEDIUM).text_color(rgb(if revert_enabled { MUTED } else { FAINT }))
                    .child("Revert").on_click(on_revert),
            )
            .child(v_divider(18.0).mx(px(2.)))
        })
        .child(icon_btn(undo_id, glyph::UNDO, undo_on).on_click(on_undo))
        .child(icon_btn(redo_id, glyph::REDO, redo_on).on_click(on_redo))
        .child(v_divider(18.0).mx(px(2.)))
        .child(with_focus_ring(primary(primary_id, primary_label, primary_on).on_click(on_primary), primary_focused))
}

fn top_bar(app: &Leiifa, cx: &mut Cx) -> impl IntoElement {
    let is_libhmk = app.conn.usb_mode == UsbMode::CustomLibhmk;
    let primary_focused = app.focus_area == Some(FocusArea::PrimaryAction);
    let prof_idx = app.libhmk.as_ref().map(|s| s.profile as usize).unwrap_or(0).min(3);
    let prof_color_hex = crate::libhmk_ui::profile_glow_color(prof_idx);
    let fw_note = app.fw_progress_text().or_else(|| (!is_libhmk && app.busy()).then(|| "Syncing with keyboard...".into()));

    let left_half: Div = if is_libhmk {
        let icon_badge = icon_box(28.0)
            .id("top-prof-icon").rounded_full().border_2().border_color(rgb(prof_color_hex)).bg(rgb(FIELD)).cursor_pointer()
            .child(icon(app.profile_icon(prof_idx)).size(px(14.)).text_color(rgb(TEXT)))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _, _, cx| { this.profile_icon_picker_open = !this.profile_icon_picker_open; cx.notify(); }));

        let editing_txt = app.profile_editing.as_ref().filter(|(idx, _)| *idx == prof_idx).map(|(_, t)| format!("{t}|"));
        let title_row: AnyElement = if let Some(draft_txt) = editing_txt {
            row().gap_2()
                .child(row().id("top-prof-input").w(px(164.)).h(px(28.)).px_2().rounded_md().bg(rgb(FIELD)).border_1().border_color(rgb(accent())).text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(TEXT)).child(draft_txt).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()))
                .child(
                    div().id("top-prof-ok").px_2().py(px(3.)).rounded_sm().bg(rgb(accent())).text_size(px(11.)).font_weight(FontWeight::BOLD).text_color(rgb(on_accent())).cursor_pointer().child("Save")
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(|this, _, _, cx| { this.commit_profile_rename(); cx.notify(); })),
                )
                .into_any_element()
        } else {
            let (open, locked, store) = (app.profile_menu_open, app.busy() || app.calibrating(), app.profile_menu_bounds.clone());
            row()
                .id("top-prof-dd").relative().gap_2().h(px(32.)).px(px(10.)).rounded_md()
                .bg(rgb(if open { PANEL_HI } else { FIELD })).border_1().border_color(rgb(if open { accent() } else { LINE }))
                .when(!locked, |d| d.cursor_pointer().hover(|s| s.border_color(rgb(if open { accent() } else { MUTED })).bg(rgb(PANEL_HI))))
                .when(locked, |d| d.opacity(0.6))
                .child(txt(app.profile_name(prof_idx).to_string(), 13.5, FontWeight::SEMIBOLD, TEXT).whitespace_nowrap())
                .child(chip(&format!("P{}", prof_idx + 1)).font_family(MONO_FONT))
                .child(icon(if open { glyph::CHEV_UP } else { glyph::CHEV_DOWN }).size(px(15.)).text_color(rgb(if open { TEXT } else { MUTED })))
                .child(measure_bounds(move |b| { *store.borrow_mut() = Some(b); }))
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    if !this.busy() && !this.calibrating() {
                        this.profile_menu_open = !this.profile_menu_open;
                        this.profile_icon_picker_open = false;
                        this.libhmk_confirm_action = None;
                        cx.notify();
                    }
                }))
                .into_any_element()
        };

        let inline_icon_bar = app.profile_icon_picker_open.then(|| {
            let cur_ic = app.profile_meta[prof_idx].icon_idx % PROFILE_ICONS.len();
            row()
                .gap_1().px_2().py(px(3.)).rounded_md().bg(rgb(FIELD)).border_1().border_color(rgb(LINE))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .children(PROFILE_ICONS.iter().enumerate().map(|(i, &(_lbl, g))| {
                    let on = cur_ic == i;
                    icon_box(24.0)
                        .id(("top-ic-pick", i)).rounded_sm().cursor_pointer().bg(rgb(if on { accent() } else { PANEL }))
                        .child(icon(g).size(px(13.)).text_color(rgb(if on { on_accent() } else { BODY })))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.set_profile_icon(prof_idx, i);
                            this.profile_icon_picker_open = false;
                            cx.notify();
                        }))
                }))
        });

        row().gap(px(10.)).flex_1().min_w_0()
            .child(icon_badge).child(title_row).children(inline_icon_bar)
            .child(txt("/", 13.0, FontWeight::NORMAL, FAINT))
            .child(txt(app.page.title(), 13.5, FontWeight::MEDIUM, MUTED).whitespace_nowrap())
            .when_some(fw_note, |d, msg| d.child(status_pill(msg, WARN, WARN_BG, WARN_BORDER)))
    } else {
        row().gap_3().flex_1().min_w_0()
            .child(txt(app.page.title(), 14.5, FontWeight::SEMIBOLD, TEXT).whitespace_nowrap())
            .when_some(fw_note, |d, msg| d.child(status_pill(msg, WARN, WARN_BG, WARN_BORDER)))
    };

    let right_half = if is_libhmk {
        let hmk_n = app.libhmk_change_count();
        let locked = app.busy() || app.calibrating();
        toolbar_actions(
            hmk_n,
            "hmk-changes", "hmk-revert", "hmk-undo", "hmk-redo", "hmk-save",
            if app.libhmk_saving() { "Saving…" } else { "Save" },
            !locked,
            app.libhmk_can_undo() && !locked,
            app.libhmk_can_redo() && !locked,
            hmk_n > 0 && !locked,
            primary_focused,
            cx.listener(|this, _, _, cx| { this.open_dialog(Dialog::CustomReview); cx.notify(); }),
            cx.listener(|this, _, _, cx| { if !this.busy() && !this.calibrating() { this.libhmk_revert(); cx.notify(); } }),
            cx.listener(|this, _, _, cx| { if this.libhmk_can_undo() && !this.busy() && !this.calibrating() { this.libhmk_undo(); cx.notify(); } }),
            cx.listener(|this, _, _, cx| { if this.libhmk_can_redo() && !this.busy() && !this.calibrating() { this.libhmk_redo(); cx.notify(); } }),
            cx.listener(|this, _, _, cx| this.libhmk_save(cx)),
        )
    } else {
        let dirty = app.drafts.is_dirty();
        let n = if dirty { app.drafts.changes().len() } else { 0 };
        let applying = app.busy() && dirty && !app.calibrating();
        toolbar_actions(
            n,
            "changes", "revert", "undo", "redo", "apply",
            if applying { "Writing…" } else { "Apply changes" },
            true,
            app.drafts.can_undo(),
            app.drafts.can_redo(),
            dirty && !app.busy() && !app.calibrating(),
            primary_focused,
            cx.listener(|this, _, _, cx| { this.open_dialog(Dialog::Review); cx.notify(); }),
            cx.listener(|this, _, _, cx| { this.revert(); cx.notify(); }),
            cx.listener(|this, _, _, cx| { this.undo(); cx.notify(); }),
            cx.listener(|this, _, _, cx| { this.redo(); cx.notify(); }),
            cx.listener(|this, _, _, cx| { if this.drafts.is_dirty() && !this.busy() && !this.calibrating() { this.open_dialog(Dialog::Review); cx.notify(); } }),
        )
    };

    row().justify_between().gap_4().w_full().h(px(52.)).px_5().bg(rgb(PANEL_TOP)).border_b_1().border_color(rgb(LINE_SUBTLE))
        .child(left_half).child(right_half)
}

fn look_switch(app: &Leiifa, prefix: &'static str, cx: &mut Cx) -> impl IntoElement {
    segmented_track().children([("white", "White", true), ("black", "Black", false)].map(|(suffix, lbl, white)| {
        let key = format!("{prefix}-look-{suffix}");
        segmented_item(SharedString::from(key.clone()), key, lbl, app.white == white).on_click(cx.listener(move |this, _, _, cx| {
            this.white = white;
            cx.notify();
        }))
    }))
}

// ---------------------------------------------------------------- banners

fn banner(id: &'static str, bg: u32, border: u32, fg: u32, text: String) -> Stateful<Div> {
    row()
        .id(id).gap_3().w_full().px_4().py(px(10.)).rounded_lg().bg(rgb(bg)).border_1().border_color(rgb(border))
        .text_size(px(13.)).text_color(rgb(TEXT))
        .child(icon(glyph::WARNING).size(px(18.)).text_color(rgb(fg)))
        .child(div().flex_1().min_w_0().child(text))
}

#[allow(clippy::too_many_arguments)]
fn nav_banner(id: &'static str, bg: u32, border: u32, fg: u32, text: String, btn_id: &'static str, btn_lbl: &'static str, target: Page, cx: &mut Cx) -> AnyElement {
    banner(id, bg, border, fg, text)
        .child(button(btn_id, btn_lbl, true).on_click(cx.listener(move |this, _, _, cx| {
            this.set_page(target);
            cx.notify();
        })))
        .into_any_element()
}

fn cal_banner(id: &'static str, btn_id: &'static str, on_switch_page: bool, text: String, cx: &mut Cx) -> AnyElement {
    if on_switch_page {
        banner(id, WARN_BG, WARN_BORDER, WARN, text).into_any_element()
    } else {
        nav_banner(id, WARN_BG, WARN_BORDER, WARN, text, btn_id, "Go to Switch selector", Page::Switch, cx)
    }
}

fn banners(app: &Leiifa, cx: &mut Cx) -> Vec<AnyElement> {
    let mut out = Vec::new();
    let c = &app.conn;
    if let Some(cal) = &app.calib {
        let left = cal.progress.targets.len() - cal.progress.done();
        let text = if left == 0 {
            "Calibration is running. Every selected key was pressed fully. Click Finish and save.".into()
        } else {
            format!("Calibration is running. Press the {left} highlighted {} all the way down, then click Finish and save.", plural(left, "key", "keys"))
        };
        out.push(cal_banner("b-cal", "go-switch", app.page == Page::Switch, text, cx));
    }
    if let Some((targets, pressed)) = &app.libhmk_cal {
        let left = targets.len().saturating_sub(pressed.len());
        let text = if left == 0 {
            "Calibration is running. Every highlighted key was pressed. Click Finish and save.".into()
        } else {
            format!("Calibration is running. Press the {left} highlighted {} all the way down, then click Finish and save.", plural(left, "key", "keys"))
        };
        out.push(cal_banner("b-hmk-cal", "go-hmk-switch", app.page == Page::Switch, text, cx));
    }
    if c.usb_mode == UsbMode::DuckBreadIap {
        out.push(nav_banner(
            "b-iap", WARN_BG, WARN_BORDER, WARN,
            "Keyboard is in update mode. Open General settings to install Stock HE 1.01 or LeiifaMLv2.".into(),
            "go-iap-fw", "Firmware updater", Page::General, cx,
        ));
    } else if c.usb_mode != UsbMode::CustomLibhmk && !c.connected {
        let mut text = "Keyboard not connected. Plug it in and close any web configurator tab so this app can connect.".to_string();
        if app.drafts.is_dirty() { text.push_str(" Your unsaved changes are kept."); }
        out.push(
            banner("b-conn", BAD_BG, BAD_BORDER, BAD, text)
                .child(button("reconnect", "Try again", true).on_click(cx.listener(|this, _, _, cx| this.reconnect(cx))))
                .into_any_element(),
        );
    } else if c.usb_mode != UsbMode::CustomLibhmk && c.unverified() && !c.override_unverified {
        out.push(nav_banner(
            "b-fw", WARN_BG, WARN_BORDER, WARN,
            format!("Firmware {} has not been verified with Leiifa60 HE, so writes are disabled. Reading still works.", c.he_version),
            "go-general", "Settings", Page::General, cx,
        ));
    }
    if c.usb_mode == UsbMode::StockHe101 && app.page == Page::Lighting && app.light_locked {
        out.push(banner("b-light-lock", WARN_BG, WARN_BORDER, WARN, "Lighting is locked by the keyboard, so lighting controls are disabled.".into()).into_any_element());
    }
    out
}

// ---------------------------------------------------------------- page body

fn page(app: &mut Leiifa, cx: &mut Cx, compact: bool, content_w: f32, height: f32) -> AnyElement {
    let is_libhmk = app.conn.usb_mode == UsbMode::CustomLibhmk;
    let mut main_col = col().items_center().gap_3().w_full();
    let mut content = col().relative().gap_3().w_full();
    if app.page.has_keyboard() {
        let with_layers = matches!(app.page, Page::Remap | Page::Advanced);
        let h_cap = |max_s: f32| ((height - 190.0) * 0.42 / keyboard::CASE_H).clamp(0.54, max_s);
        if with_layers {
            let max_s = if is_libhmk { if compact { 0.72 } else { 0.76 } } else if compact { 0.88 } else { 0.96 };
            let avail_kb = (content_w - if is_libhmk { 130.0 } else { 126.0 } - 24.0).max(540.0);
            let scale = (avail_kb / keyboard::CASE_W).min(h_cap(max_s)).clamp(0.54, max_s);
            let rail = if is_libhmk { crate::libhmk_ui::layers_rail(app, cx) } else { crate::remap::layers_rail(app, cx) };
            main_col = main_col.child(div().flex().items_start().justify_center().gap_4().w_full().child(rail).child(keyboard::render_scaled(app, scale, cx)));
        } else {
            let max_s = if is_libhmk { if compact { 0.75 } else { 0.79 } } else { 1.0 };
            let scale = ((content_w - 16.0).max(600.0) / keyboard::CASE_W).min(h_cap(max_s)).clamp(0.54, max_s);
            if app.page == Page::Quick {
                let case_w = keyboard::CASE_W * scale;
                let ear_x = (14.0 * scale).round();
                let chassis_w = case_w - ear_x;
                let align_to_chassis = chassis_w >= 620.0;
                let strip_wrap = div().flex().flex_none().flex_basis(Length::Auto)
                    .map(|d| if align_to_chassis { d.ml(px(ear_x)).w(px(chassis_w)) } else { d.w(px(620.0f32.min(content_w))) })
                    .child(quick_telemetry_strip(app));
                main_col = main_col.child(
                    col().flex_none().flex_basis(Length::Auto).gap(px(6.))
                        .map(|d| if align_to_chassis { d.items_start().w(px(case_w)) } else { d.items_center().w_full() })
                        .child(keyboard::render_scaled(app, scale, cx)).child(strip_wrap),
                );
            } else {
                main_col = main_col.child(keyboard::render_scaled(app, scale, cx));
            }
        }
        content = content.child(studio_selection_bar(app, cx, if is_libhmk { app.page != Page::Switch || app.libhmk_cal.is_none() } else { app.page != Page::Advanced }));
    } else {
        content = content.child(plain_heading(app, cx));
    }
    let body: AnyElement = match app.page {
        Page::Quick if is_libhmk => crate::libhmk_ui::quick_page(app, cx).into_any_element(),
        Page::Actuation if is_libhmk => crate::libhmk_ui::actuation_page(app, cx).into_any_element(),
        Page::Rapid if is_libhmk => crate::libhmk_ui::rapid_page(app, cx).into_any_element(),
        Page::Lighting if is_libhmk => crate::libhmk_ui::lighting_studio(app, cx).into_any_element(),
        Page::Remap if is_libhmk => crate::libhmk_ui::remap_page(app, cx).into_any_element(),
        Page::Advanced if is_libhmk => crate::libhmk_ui::advanced_page(app, cx).into_any_element(),
        Page::Switch if is_libhmk => crate::libhmk_ui::switch_calibration_page(app, cx).into_any_element(),
        Page::Quick => quick(app, cx).into_any_element(),
        Page::Actuation => actuation(app, cx).into_any_element(),
        Page::Rapid => rapid(app, cx).into_any_element(),
        Page::General => general(app, cx).into_any_element(),
        Page::Help => about(app, cx).into_any_element(),
        Page::Lighting => lighting_page(app, cx).into_any_element(),
        Page::Remap => crate::remap::remap_page(app, cx).into_any_element(),
        Page::Advanced => crate::advanced::advanced_page(app, cx).into_any_element(),
        Page::Switch => switch_page(app, cx).into_any_element(),
        Page::Backups => backups_page(app, cx).into_any_element(),
    };
    let content = content.child(body).with_animation(("page", app.page_anim), fx::anim(fx::MOVE_MS), |d, t| d.opacity(t).top(px(lerp(12.0, 0.0, t))));
    main_col.child(content).into_any_element()
}

// ---------------------------------------------------------------- backups

fn format_file_size(bytes: u64) -> String {
    if bytes >= 1024 { format!("{:.1} KB", bytes as f64 / 1024.0) } else { format!("{bytes} B") }
}

fn backup_restore_btn(restore_key: String, armed: bool, can_restore: bool, cx: &mut Cx) -> Stateful<Div> {
    primary("bak-restore-btn", if armed { "Click again to restore to keyboard" } else { "Restore to keyboard" }, can_restore)
        .flex().justify_center().w_full()
        .when(armed, |d| d.bg(rgb(WARN)).text_color(rgb(0x1a1a1a)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, _, cx| {
            if can_restore && !this.busy() && !this.calibrating() {
                if this.backup_confirm.as_deref() == Some(restore_key.as_str()) {
                    this.restore_selected_backup(cx);
                } else {
                    this.backup_confirm = Some(restore_key.clone());
                    cx.notify();
                }
            }
        }))
}

fn backups_page(app: &Leiifa, cx: &mut Cx) -> Div {
    let locked = app.busy() || app.calibrating();
    let mode = app.conn.usb_mode;
    let is_custom = mode == UsbMode::CustomLibhmk;
    let is_stock = mode == UsbMode::StockHe101 && app.conn.connected;
    let can_save = !locked && (is_custom || is_stock);
    let save_hint = if is_custom {
        "Saves all 4 profiles P1 to P4, lighting, macros, gamepad bindings, and switch travel types."
    } else if is_stock {
        "Saves your Stock HE 1.01 actuation, Rapid Trigger, lighting, keymap, macros, and advanced keys."
    } else {
        "Connect your keyboard to save a new backup."
    };

    let top_actions = row()
        .flex_wrap().justify_between().gap_3().w_full().p_4().rounded_xl().bg(rgb(PANEL)).border_1().border_color(rgb(LINE))
        .child(
            col().gap(px(2.)).flex_1().min_w_0()
                .child(row().gap_2().child(txt("Backup library", 15.0, FontWeight::BOLD, TEXT)).child(help(app, cx, Topic::Backups, 0)))
                .child(small_text(save_hint)),
        )
        .child(
            row().gap_2()
                .child(button("bak-refresh", "Refresh list", !locked).on_click(cx.listener(|this, _, _, cx| { this.refresh_backups(); cx.notify(); })))
                .child(primary("bak-save", if app.busy() { "Working..." } else { "Save backup now" }, can_save).on_click(cx.listener(|this, _, _, cx| this.save_backup_now(cx)))),
        );

    let mut list_rows = col().id("bak-list").gap_2().w_full().max_h(px(460.)).overflow_y_scroll().pr_1();
    if app.backups.is_empty() {
        list_rows = list_rows.child(div().p_4().rounded_lg().bg(rgb(FIELD)).child(body_text("No backups yet. Click Save backup now to create one.", false)));
    } else {
        for (idx, entry) in app.backups.iter().enumerate() {
            let selected = app.backup_selected.as_ref() == Some(&entry.path);
            let (path_sel, path_del) = (entry.path.clone(), entry.path.clone());
            let del_key = format!("bak-del-{}", entry.filename);
            let del_armed = app.backup_confirm.as_deref() == Some(del_key.as_str());
            let (kind_lbl, kind_fg, kind_bg, kind_border, summary_txt) = match &entry.kind {
                BackupKind::Custom(b) => ("LeiifaMLv2 4-profile", OK, OK_BG, OK_BORDER, b.summary()),
                BackupKind::Stock(b) => ("Stock HE 1.01", 0x60a5fa, PANEL_HI, LINE, stock_backup_summary(b)),
                BackupKind::Invalid(err) => ("Unrecognized", BAD, BAD_BG, BAD_BORDER, err.clone()),
            };
            list_rows = list_rows.child(
                row()
                    .id(("bak-row", idx)).gap_3().w_full().p_3().rounded_lg()
                    .bg(rgb(if selected { PANEL_HI } else { FIELD })).border_1().border_color(rgb(if selected { accent() } else { LINE_SUBTLE }))
                    .cursor_pointer().hover(|s| s.border_color(rgb(if selected { accent() } else { MUTED })))
                    .child(
                        col().gap_1().flex_1().min_w_0()
                            .child(row().gap_2().child(txt(entry.filename.clone(), 13.5, FontWeight::SEMIBOLD, TEXT).whitespace_nowrap().overflow_hidden()).child(status_pill(kind_lbl, kind_fg, kind_bg, kind_border)))
                            .child(txt(summary_txt, 12.0, FontWeight::NORMAL, BODY))
                            .child(small_text(format!("{} · {}", entry.modified_label, format_file_size(entry.size_bytes)))),
                    )
                    .child(
                        div()
                            .id(("bak-del", idx)).flex_none().px_2().py(px(5.)).rounded_md()
                            .bg(rgb(if del_armed { BAD } else { PANEL })).border_1().border_color(rgb(if del_armed { BAD } else { LINE }))
                            .text_size(px(11.5)).font_weight(if del_armed { FontWeight::BOLD } else { FontWeight::MEDIUM })
                            .text_color(rgb(if del_armed { 0xffffff } else { MUTED }))
                            .when(!locked, |d| d.cursor_pointer().hover(|s| s.border_color(rgb(BAD)).text_color(rgb(if del_armed { 0xffffff } else { BAD }))))
                            .child(if del_armed { "Confirm?" } else { "Delete" })
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !this.busy() && !this.calibrating() {
                                    if this.backup_confirm.as_deref() == Some(del_key.as_str()) { this.delete_backup_file(&path_del, cx); }
                                    else { this.backup_confirm = Some(del_key.clone()); cx.notify(); }
                                }
                            })),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.backup_selected = Some(path_sel.clone());
                        this.backup_confirm = None;
                        cx.notify();
                    })),
            );
        }
    }

    let left_card = card()
        .flex_1().min_w_0().min_h(px(360.)).p_5().gap_3()
        .child(row().justify_between().child(card_title("Saved backups", false, true)).child(chip(&format!("{} {}", app.backups.len(), plural(app.backups.len(), "file", "files")))))
        .child(list_rows);

    let selected_entry = app.backup_selected.as_ref().and_then(|sel| app.backups.iter().find(|b| &b.path == sel));
    let mut right_card = card().flex_none().flex_basis(px(420.)).w(px(420.)).min_h(px(360.)).p_5().gap_3().child(card_title("Backup details", false, true));

    if let Some(entry) = selected_entry {
        let restore_key = format!("bak-rst-{}", entry.filename);
        let restore_armed = app.backup_confirm.as_deref() == Some(restore_key.as_str());
        match &entry.kind {
            BackupKind::Custom(b) => {
                let sw_str = if b.switch_types.as_ref().is_some_and(|v| v.len() == madctl::libhmk::NUM_KEYS) { "Included · 61 keys" } else { "Not included" };
                let prof_grid = col().gap(px(4.)).w_full().children(b.profiles.iter().enumerate().map(|(pi, prof)| {
                    let rt_n = prof.actuation.iter().filter(|a| a.rt_down > 0).count();
                    let adv_n = prof.advanced_keys.iter().filter(|ak| ak.kind_id() != 0).count();
                    let gp_n = prof.gamepad_buttons.iter().filter(|&&btn| btn != 0).count();
                    let is_act = pi as u8 == b.active_profile;
                    row()
                        .justify_between().px_3().py(px(5.)).rounded_md().bg(rgb(if is_act { PANEL_HI } else { FIELD }))
                        .border_1().border_color(rgb(if is_act { accent() } else { LINE })).text_size(px(12.))
                        .child(txt(if is_act { format!("P{} · Active", pi + 1) } else { format!("P{}", pi + 1) }, 12.0, FontWeight::BOLD, if is_act { accent() } else { TEXT }))
                        .child(txt(format!("{rt_n} RT · {adv_n} Adv · {gp_n} Gamepad"), 12.0, FontWeight::NORMAL, BODY))
                }));
                let mismatch_hint = (!is_custom).then_some(if mode == UsbMode::StockHe101 {
                    "This backup is for LeiifaMLv2. Switch to LeiifaMLv2 in General settings to restore it."
                } else {
                    "Connect a keyboard running LeiifaMLv2 to restore this backup."
                });
                right_card = right_card
                    .child(
                        inset_box().gap_2().border_color(rgb(LINE))
                            .child(spec_row("Type", "LeiifaMLv2 4-profile"))
                            .child(spec_row("Saved", if b.created_at.is_empty() { entry.modified_label.clone() } else { b.created_at.clone() }))
                            .child(spec_row("Firmware", format!("v{}.{:02}", b.firmware_version >> 8, b.firmware_version & 0xFF)))
                            .child(spec_row("USB polling rate", if b.options.high_polling_rate_enabled { "8000 Hz" } else { "1000 Hz" }))
                            .child(spec_row("Analog gamepad", if b.options.xinput_enabled { "Enabled" } else { "Off" }))
                            .child(spec_row("Switch travel map", sw_str)),
                    )
                    .child(caps_label("PROFILES INCLUDED"))
                    .child(prof_grid)
                    .child(small_text(b.summary()))
                    .child(div().flex_1())
                    .when_some(mismatch_hint, |d, hint| d.child(info_box(hint)))
                    .child(backup_restore_btn(restore_key, restore_armed, !locked && is_custom, cx));
            }
            BackupKind::Stock(b) => {
                let rt_n = b.rt.iter().filter(|r| r.on).count();
                let macros_n = b.macros.as_ref().map_or(0, |v| v.iter().filter(|m| !m.is_empty()).count());
                let adv_n = b.dks.as_ref().map_or(0, Vec::len) + b.tap_dance.as_ref().map_or(0, Vec::len) + b.key_pairs.as_ref().map_or(0, Vec::len);
                let light_name = b.lighting.as_ref().map_or_else(|| "Not saved".into(), |l| l.light_info.effect.plain_name());
                let comp = match b.competitive_mode { Some(true) => "On", Some(false) => "Off", None => "Not saved" };
                let mismatch_hint = if mode == UsbMode::CustomLibhmk {
                    Some("This backup is for Stock HE 1.01. Switch to Stock HE 1.01 in General settings to restore it.")
                } else if !is_stock {
                    Some("Connect a keyboard running Stock HE 1.01 to restore this backup.")
                } else if !app.can_write() {
                    Some("Writes are locked for this unverified firmware version. Enable writes in General settings first.")
                } else {
                    None
                };
                right_card = right_card
                    .child(
                        inset_box().gap_2().border_color(rgb(LINE))
                            .child(spec_row("Type", "Stock HE 1.01"))
                            .child(spec_row("Device", b.device.clone()))
                            .child(spec_row("Firmware", format!("Stock HE {}", b.he_version)))
                            .child(spec_row("Rapid Trigger", format!("{rt_n} keys enabled")))
                            .child(spec_row("Deadzone", format!("{:.2} / {:.2} mm", b.deadzone.top, b.deadzone.bottom)))
                            .child(spec_row("Competitive mode", comp))
                            .child(spec_row("Lighting", light_name))
                            .child(spec_row("Macros and advanced", format!("{macros_n} macros · {adv_n} advanced"))),
                    )
                    .child(div().flex_1())
                    .when_some(mismatch_hint, |d, hint| d.child(info_box(hint)))
                    .child(backup_restore_btn(restore_key, restore_armed, !locked && is_stock && app.can_write(), cx));
            }
            BackupKind::Invalid(err) => {
                right_card = right_card.child(info_box("This file could not be loaded as a valid keyboard backup.")).child(small_text(err.clone()));
            }
        }
    } else {
        right_card = right_card.child(body_text("Select a backup on the left to inspect its contents or restore it to your keyboard.", false));
    }

    col().gap_4().w_full().child(top_actions).child(div().flex().flex_wrap().items_start().gap_4().w_full().child(left_card.min_w(px(300.))).child(right_card))
}

fn plain_heading(app: &Leiifa, cx: &mut Cx) -> impl IntoElement {
    let is_libhmk = app.conn.usb_mode == UsbMode::CustomLibhmk;
    row().gap_2().w_full()
        .child(txt(app.page.title(), 17.0, FontWeight::SEMIBOLD, TEXT))
        .when_some(page_topic(app.page, is_libhmk), |d, t| d.child(help(app, cx, t, 1)))
}

// ---------------------------------------------------------------- telemetry & selection bar

const CONT_RT_TEAL: u32 = 0x14b8a6;
const ADV_DOT_VIOLET: u32 = 0xa78bfa;

fn libhmk_key_adv_tag(st: &madctl::libhmk::LibhmkStatus, k: u8) -> Option<&'static str> {
    use madctl::libhmk::AdvancedKeyData as D;
    let tag_of = |ak: &madctl::libhmk::AdvancedKey| -> Option<&'static str> {
        let hit = ak.kind_id() != 0 && (ak.key == k || matches!(ak.data, D::NullBind { secondary_key, .. } if secondary_key == k));
        hit.then_some(match ak.data {
            D::NullBind { behavior: 4, .. } => "RS",
            D::NullBind { .. } => "SOCD",
            D::Dks { .. } => "DKS",
            D::TapHold { .. } => "MT",
            D::Toggle { .. } => "TGL",
            D::Macro { .. } => "Macro",
            D::None => "",
        }).filter(|s| !s.is_empty())
    };
    st.advanced_keys.iter().filter(|ak| ak.layer == 0).find_map(tag_of).or_else(|| st.advanced_keys.iter().find_map(tag_of))
}

fn stock_key_adv_tag(d: &madctl::draft::Perf, m_idx: usize) -> Option<&'static str> {
    use madctl::features::advanced::{AdvancedRef, PairMode};
    let pos = ((m_idx / proto::COLS) as u8, (m_idx % proto::COLS) as u8);
    if let Some(p) = d.key_pairs.iter().find(|p| p.mode != PairMode::None && (p.key1 == pos || p.key2 == pos)) {
        return Some(if p.mode == PairMode::RappySnappy { "RS" } else { "SOCD" });
    }
    d.keymap.layers.iter().find_map(|layer| {
        layer.get(m_idx).and_then(|&code| madctl::features::advanced::classify_keycode(code)).map(|adv| match adv {
            AdvancedRef::Dks(_) => "DKS",
            AdvancedRef::Mt(_) => "MT",
            AdvancedRef::Tgl(_) => "TGL",
        })
    })
}

fn format_act_range(lo: f32, hi: f32) -> String {
    if !lo.is_finite() { "Act -".into() }
    else if (hi - lo).abs() < 0.005 { format!("Act {lo:.2} mm") }
    else { format!("Act {lo:.2}-{hi:.2} mm") }
}

fn format_multi_selection(total: usize, lo: f32, hi: f32, rt_on: usize) -> (Option<u32>, String, u32, bool, bool) {
    let act_part = if (hi - lo).abs() < 0.005 { format!("Act {lo:.2} mm") } else { "Act mixed".into() };
    let rt_part = if rt_on == 0 { "RT Off".into() } else { format!("RT on {rt_on}/{total}") };
    (Some(accent()), format!("{total} keys · {act_part} · {rt_part}"), TEXT, true, true)
}

fn quick_telemetry_strip(app: &Leiifa) -> impl IntoElement {
    let is_libhmk = app.conn.usb_mode == UsbMode::CustomLibhmk;
    let (loaded, act_str, rt_n, cont_n, adv_n, adv_cap) = if is_libhmk {
        if let Some(st) = app.libhmk.as_ref() {
            let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
            for led_idx in 0..madctl::libhmk::NUM_KEYS {
                let mm = st.key_actuation_mm(led_idx, app.libhmk_key_travel(led_idx));
                lo = lo.min(mm); hi = hi.max(mm);
            }
            let rt_count = (0..madctl::libhmk::NUM_KEYS).filter(|&k| st.key_rt_enabled(k)).count();
            let cont_count = (0..madctl::libhmk::NUM_KEYS).filter(|&k| st.key_rt_continuous(k)).count();
            let adv_count = st.advanced_keys.iter().filter(|ak| ak.kind_id() != 0).count();
            (true, format_act_range(lo, hi), rt_count, cont_count, adv_count, madctl::libhmk::NUM_ADVANCED_KEYS)
        } else {
            (false, "Act -".into(), 0, 0, 0, madctl::libhmk::NUM_ADVANCED_KEYS)
        }
    } else if let Some(d) = app.draft() {
        let (mut lo, mut hi, mut rt_count) = (f32::INFINITY, f32::NEG_INFINITY, 0usize);
        for pk in LAYOUT.iter() {
            let m_idx = proto::key_index(pk.row as usize, pk.col as usize);
            if let Some(&mm) = d.actuation.get(m_idx) { lo = lo.min(mm); hi = hi.max(mm); }
            if d.rt.get(m_idx).is_some_and(|r| r.on) { rt_count += 1; }
        }
        (true, format_act_range(lo, hi), rt_count, 0, madctl::draft::advanced_usage(d).total(), madctl::features::advanced::MAX_ADVANCED_KEYS)
    } else {
        (false, "Act -".into(), 0, 0, 0, madctl::features::advanced::MAX_ADVANCED_KEYS)
    };

    let deepest: Option<(&'static str, f32)> = app.live.as_ref().and_then(|live| {
        let mut best: Option<(&'static str, f32)> = None;
        for (led_idx, pk) in LAYOUT.iter().enumerate() {
            if is_libhmk && led_idx >= madctl::libhmk::NUM_KEYS { break; }
            let m_idx = proto::key_index(pk.row as usize, pk.col as usize);
            let depth = if is_libhmk {
                let mm = app.libhmk_live_mm(led_idx, m_idx);
                (mm > 0.05).then_some(mm)
            } else {
                live.get(m_idx).map(|k| k.depth).filter(|&d| d > 0.05)
            };
            if let Some(mm) = depth && best.is_none_or(|(_, cur)| mm > cur) { best = Some((keyboard::short_label(pk), mm)); }
        }
        best
    });

    let telem_pill = |dot_c: Option<u32>, text: String, fg: u32, bg_col: u32, border_col: u32, bold: bool, glow: bool| {
        row()
            .flex_none().flex_basis(Length::Auto).gap(px(6.)).h(px(26.)).px(px(9.)).rounded_full()
            .bg(rgb(bg_col)).border_1().border_color(rgb(border_col))
            .when_some(dot_c, |d, col| {
                d.child(dot(6.0, col).when(glow, |de| de.shadow(vec![BoxShadow {
                    color: rgba(0x4ade8099).into(), offset: point(px(0.), px(0.)), blur_radius: px(6.), spread_radius: px(1.),
                }])))
            })
            .child(mono(text, 11.0, if bold { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM }, fg).whitespace_nowrap())
    };

    let rt_active = loaded && rt_n > 0;
    let rt_text = if rt_active { format!("RT · {rt_n} {}", plural(rt_n, "key", "keys")) } else { "RT · Off".into() };
    let adv_active = adv_n > 0;

    let left_pills = row()
        .flex_none().flex_basis(Length::Auto).gap(px(6.))
        .child(telem_pill(None, act_str, if loaded { BODY } else { MUTED }, SURFACE_CHROME, LINE_SUBTLE, false, false))
        .child(telem_pill(Some(if rt_active { accent() } else { FAINT }), rt_text, if rt_active { TEXT } else { MUTED }, SURFACE_CHROME, if rt_active { LINE } else { LINE_SUBTLE }, rt_active, false))
        .when(is_libhmk && loaded && cont_n > 0, |d| d.child(telem_pill(Some(CONT_RT_TEAL), format!("Cont. RT · {cont_n}"), TEXT, SURFACE_CHROME, LINE, true, false)))
        .when(loaded, |d| {
            d.child(telem_pill(
                adv_active.then_some(ADV_DOT_VIOLET),
                if adv_active { format!("Adv · {adv_n}") } else { format!("Adv · 0/{adv_cap}") },
                if adv_active { TEXT } else { MUTED }, SURFACE_CHROME, if adv_active { LINE } else { LINE_SUBTLE }, adv_active, false,
            ))
        })
        .when(is_libhmk && loaded, |d| {
            let t2_info = app.libhmk.as_ref().and_then(|st| {
                let pc = st.perf_config?;
                let n = pc.priority_key_count();
                if pc.hyper_tachyon && n > 0 {
                    let active = st.rgb.is_some_and(|r| r.tachyon_mode);
                    Some((n, active))
                } else {
                    None
                }
            });
            let tourn_on = app.libhmk.as_ref().and_then(|st| st.perf_config).is_some_and(|pc| pc.tournament_safe);
            d.when_some(t2_info, |d, (t2_n, active)| {
                let dot_c = if active { OK } else { WARN };
                d.child(telem_pill(
                    Some(dot_c),
                    format!("T2 · {t2_n} {}", plural(t2_n, "key", "keys")),
                    TEXT, SURFACE_CHROME, LINE, true, false,
                ))
            })
            .when(tourn_on, |d| {
                d.child(telem_pill(Some(OK), "Tournament Safe".into(), OK, OK_BG, OK_BORDER, true, false))
            })
        });

    row().flex_none().flex_basis(Length::Auto).justify_between().gap_2().w_full().h(px(28.))
        .child(left_pills)
        .when_some(deepest, |r, (lbl, mm)| {
            r.child(telem_pill(Some(OK), format!("{lbl} · {mm:.2} mm"), OK, OK_BG, OK_BORDER, true, true))
        })
}

fn quick_selection_status(app: &Leiifa) -> (Option<u32>, String, u32, bool, bool) {
    let n = app.selected.len();
    if n == 0 {
        return (None, "Click or drag keys above to tune · Press any key to test travel".into(), MUTED, false, false);
    }
    let is_libhmk = app.conn.usb_mode == UsbMode::CustomLibhmk;

    if n == 1 {
        let m_idx = *app.selected.iter().next().unwrap();
        let found = LAYOUT.iter().enumerate().find(|(_, pk)| proto::key_index(pk.row as usize, pk.col as usize) == m_idx);
        let key_lbl = found.map_or("Key", |(_, pk)| keyboard::short_label(pk));
        if is_libhmk {
            if let (Some((led_idx, _)), Some(st)) = (found, app.libhmk.as_ref()) && led_idx < madctl::libhmk::NUM_KEYS {
                let travel = app.libhmk_key_travel(led_idx);
                let act_mm = st.key_actuation_mm(led_idx, travel);
                let cont_on = st.key_rt_continuous(led_idx);
                let rt_part = if let Some(down) = st.key_rt_down_mm(led_idx, travel) {
                    let cont = if cont_on { " · Cont." } else { "" };
                    if st.key_rt_is_split(led_idx) && let Some(up) = st.key_rt_up_mm(led_idx, travel) {
                        format!("RT {down:.2}/{up:.2} mm{cont}")
                    } else {
                        format!("RT {down:.2} mm{cont}")
                    }
                } else {
                    "RT Off".into()
                };
                let mut txt_s = format!("{key_lbl} · Act {act_mm:.2} mm · {rt_part}");
                if st.perf_config.is_some_and(|pc| pc.hyper_tachyon && pc.has_priority_key(led_idx)) {
                    txt_s.push_str(" · T2");
                }
                if let Some(adv) = libhmk_key_adv_tag(st, led_idx as u8) { txt_s.push_str(" · "); txt_s.push_str(adv); }
                return (Some(if cont_on { CONT_RT_TEAL } else { accent() }), txt_s, TEXT, true, true);
            }
        } else if let Some(d) = app.draft() {
            let act_mm = d.actuation.get(m_idx).copied().unwrap_or(0.0);
            let rt_part = match d.rt.get(m_idx).copied().filter(|r| r.on) {
                Some(r) if madctl::draft::same_mm(r.press, r.release) => format!("RT {:.2} mm", r.press),
                Some(r) => format!("RT {:.2}/{:.2} mm", r.press, r.release),
                None => "RT Off".into(),
            };
            let mut txt_s = format!("{key_lbl} · Act {act_mm:.2} mm · {rt_part}");
            if let Some(adv) = stock_key_adv_tag(d, m_idx) { txt_s.push_str(" · "); txt_s.push_str(adv); }
            return (Some(accent()), txt_s, TEXT, true, true);
        }
        return (Some(accent()), format!("{key_lbl} selected"), TEXT, true, false);
    }

    let (mut total, mut lo, mut hi, mut rt_on) = (0usize, f32::INFINITY, f32::NEG_INFINITY, 0usize);
    if is_libhmk {
        if let Some(st) = app.libhmk.as_ref() {
            for (led_idx, pk) in LAYOUT.iter().enumerate().take(madctl::libhmk::NUM_KEYS) {
                if app.selected.contains(&proto::key_index(pk.row as usize, pk.col as usize)) {
                    total += 1;
                    let mm = st.key_actuation_mm(led_idx, app.libhmk_key_travel(led_idx));
                    lo = lo.min(mm); hi = hi.max(mm);
                    if st.key_rt_enabled(led_idx) { rt_on += 1; }
                }
            }
        }
    } else if let Some(d) = app.draft() {
        for &m_idx in &app.selected {
            if let Some(&mm) = d.actuation.get(m_idx) {
                total += 1;
                lo = lo.min(mm); hi = hi.max(mm);
                if d.rt.get(m_idx).is_some_and(|r| r.on) { rt_on += 1; }
            }
        }
    }
    if total > 0 { format_multi_selection(total, lo, hi, rt_on) } else { (Some(accent()), format!("{n} keys selected"), TEXT, true, false) }
}

fn studio_selection_bar(app: &Leiifa, cx: &mut Cx, with_selection: bool) -> impl IntoElement {
    let n = app.selected.len();
    let is_libhmk = app.conn.usb_mode == UsbMode::CustomLibhmk;
    let is_hmk_per_key = is_libhmk && app.libhmk.as_ref().and_then(|s| s.rgb).is_some_and(|r| r.base_mode == 3);
    let is_stock_custom = !is_libhmk && app.draft().is_some_and(|d| d.light.effect == Effect::Custom);
    let show_sel_btns = with_selection && (app.page != Page::Lighting || is_stock_custom || is_hmk_per_key || n > 0);

    let (dot_col, status_txt, status_col, status_bold, status_mono) = if app.page == Page::Quick {
        quick_selection_status(app)
    } else if app.page == Page::Switch && app.calib.is_some() {
        (Some(WARN), "Calibrating. Press each amber key all the way down until it turns green.".into(), WARN, true, false)
    } else if app.page == Page::Switch && app.libhmk_cal.is_some() {
        (Some(WARN), "Calibrating. Press each highlighted key all the way down.".into(), WARN, true, false)
    } else if !is_libhmk && app.page == Page::Advanced && app.adv_editor.is_some() {
        (Some(accent()), "Click a key above to assign it to the editor".into(), TEXT, true, false)
    } else if n > 0 {
        (Some(accent()), format!("{n} {} selected", plural(n, "key", "keys")), TEXT, true, false)
    } else {
        let hint = match app.page {
            Page::Lighting => "Select keys above to paint per-key colors",
            Page::Remap => "Select a key above to remap",
            Page::Advanced => "Select keys above to configure an advanced key",
            Page::Switch if is_libhmk => "Select keys above to set switch travel",
            Page::Switch => "Select keys above to set switch type",
            _ => "Select keys above to edit",
        };
        (None, hint.into(), MUTED, false, false)
    };

    row()
        .flex_none().flex_basis(Length::Auto).flex_wrap().justify_between().gap_3()
        .w_full().min_h(px(40.)).px_3().py(px(5.)).rounded_lg().bg(rgb(SURFACE_CHROME)).border_1().border_color(rgb(LINE_SUBTLE))
        .child(
            row().gap(px(10.)).min_w_0()
                .child(row().gap_2().child(txt(app.page.title(), 15.0, FontWeight::SEMIBOLD, TEXT).whitespace_nowrap()).when_some(page_topic(app.page, is_libhmk), |d, t| d.child(help(app, cx, t, 1))))
                .child(v_divider(16.0))
                .child(
                    row().gap(px(6.)).min_w_0()
                        .when_some(dot_col, |d, col| d.child(dot(6.0, col)))
                        .child(
                            div().when(status_mono, |d| d.font_family(MONO_FONT).whitespace_nowrap())
                                .text_size(px(if status_mono { 12. } else { 12.5 }))
                                .font_weight(if status_bold { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                                .text_color(rgb(status_col)).child(status_txt),
                        ),
                ),
        )
        .when(show_sel_btns, |d| {
            let seg_btn = |id: &'static str, lbl: &'static str, enabled: bool| {
                fx::hover_bg(
                    row().id(id).h(px(24.)).px_2().rounded_sm().justify_center()
                        .text_size(px(11.5)).font_weight(FontWeight::MEDIUM).text_color(rgb(if enabled { BODY } else { FAINT }))
                        .when(enabled, |d| d.cursor_pointer().hover(|s| s.text_color(rgb(TEXT)))).child(lbl),
                    id, None, PANEL_HI, enabled,
                )
            };
            let grp_btn = |id: &'static str, lbl: &'static str, g: KeyGroup, cx: &mut Cx| {
                seg_btn(id, lbl, true).on_click(cx.listener(move |this, _, _, cx| { this.select_key_group(g); cx.notify(); }))
            };
            d.child(
                row().flex_none().gap(px(2.)).p(px(2.)).rounded_md().bg(rgb(FIELD)).border_1().border_color(rgb(LINE_SUBTLE))
                    .child(grp_btn("sel-wasd", "WASD", KeyGroup::Wasd, cx))
                    .child(grp_btn("sel-alphas", "Alphas", KeyGroup::Alphas, cx))
                    .child(grp_btn("sel-mods", "Modifiers", KeyGroup::Modifiers, cx))
                    .child(v_divider(14.0).mx(px(2.)))
                    .child(seg_btn("all", "All", true).on_click(cx.listener(|this, _, _, cx| { this.select_all(); cx.notify(); })))
                    .child(seg_btn("none", "Clear", n > 0).on_click(cx.listener(|this, _, _, cx| {
                        if !this.selected.is_empty() { this.clear_selection(); cx.notify(); }
                    }))),
            )
        })
}

// ---------------------------------------------------------------- value controls

fn slider(app: &Leiifa, f: Field, vertical: bool, len: f32, cx: &mut Cx) -> impl IntoElement {
    let on = app.field_enabled(f);
    let (lo, hi, _) = app.range(f);
    let frac = app.value(f).thumb().map(|v| ((v - lo) / (hi - lo)).clamp(0.0, 1.0));
    let fr = frac.unwrap_or(0.0);
    let store = app.slider_bounds.clone();
    let thumb = slider_thumb(on).absolute();
    let track = div().absolute().rounded_full().bg(rgb(TRACK));
    let fill = div().absolute().rounded_full().bg(rgb(accent()));
    div()
        .id(("slider", f as usize)).relative()
        .map(|d| if vertical { d.flex_none().w(px(18.)).h(px(len)) } else { d.flex_1().min_w(px(60.)).h(px(18.)) })
        .when(on, |d| d.cursor_pointer())
        .child(measure_bounds(move |b| { store.borrow_mut().insert(f, b); }))
        .map(|d| if vertical {
            let pos = fr * len;
            d.child(track.left(px(7.)).top_0().w(px(4.)).h(px(len)))
                .when(on && frac.is_some(), |d| d.child(fill.left(px(7.)).top_0().w(px(4.)).h(px(pos))))
                .child(thumb.left(px(1.)).top(px((pos - 8.0).clamp(0.0, len - 16.0))))
        } else {
            d.child(track.top(px(7.)).left_0().right_0().h(px(4.)))
                .when(on && frac.is_some(), |d| d.child(fill.top(px(7.)).left_0().h(px(4.)).w(relative(fr))))
                .child(thumb.top(px(1.)).left(relative(fr)).ml(px(-8.)))
        })
        .on_mouse_down(MouseButton::Left, cx.listener(move |this, e: &MouseDownEvent, _, cx| {
            this.start_slider(f, vertical, e.position);
            cx.notify();
        }))
}

fn field_display_text(app: &Leiifa, f: Field, pct: bool, mixed_label: &'static str) -> (bool, String) {
    let editing = app.editing.as_ref().filter(|(e, _)| *e == f).map(|(_, t)| t.clone());
    let text = match (&editing, app.value(f)) {
        (Some(t), _) => format!("{t}|"),
        (None, Val::Same(v)) if pct => format!("{v:.0}"),
        (None, Val::Same(v)) => format!("{v:.2}"),
        (None, Val::Mixed(..)) => mixed_label.into(),
        (None, Val::None) => "-".into(),
    };
    (editing.is_some(), text)
}

fn number_box(app: &Leiifa, f: Field, cx: &mut Cx) -> impl IntoElement {
    let (on, pct) = (app.field_enabled(f), f.is_percent());
    let (is_ed, text) = field_display_text(app, f, pct, "mixed");
    let arrow = |n: usize, g: &'static str, dir: f32, cx: &mut Cx| {
        row()
            .id(("step", f as usize * 2 + n)).w(px(20.)).h(px(14.)).justify_center().rounded_sm()
            .when(on, |d| d.cursor_pointer().hover(|s| s.bg(rgb(PANEL_HOVER))))
            .child(icon(g).size(px(12.)).text_color(rgb(if on { BODY } else { FAINT })))
            .on_click(cx.listener(move |this, _, _, cx| { this.editing = None; this.step_field(f, dir); cx.notify(); }))
    };
    row()
        .flex_none().w(px(if pct { 94. } else { 108. })).h(px(34.)).pl(px(10.)).pr(px(3.)).rounded_md()
        .bg(rgb(FIELD)).border_1().border_color(rgb(if is_ed { accent() } else { LINE }))
        .child(
            row().id(("num", f as usize)).flex_1().min_w_0().h_full().pr(px(6.)).justify_between().gap_1()
                .when(on, |d| d.cursor_text())
                .child(mono(text, 13.0, FontWeight::MEDIUM, if on { TEXT } else { FAINT }))
                .child(mono(if pct { "%" } else { "mm" }, 11.5, FontWeight::NORMAL, if on { MUTED } else { FAINT }))
                .on_click(cx.listener(move |this, _, _, cx| { this.start_editing(f); cx.notify(); })),
        )
        .child(div().w(px(1.)).h(px(18.)).mr(px(2.)).bg(rgb(LINE_SUBTLE)))
        .child(col().child(arrow(0, glyph::CHEV_UP, 1.0, cx)).child(arrow(1, glyph::CHEV_DOWN, -1.0, cx)))
}

fn plain_number_box(app: &Leiifa, f: Field, bg_col: u32, cx: &mut Cx) -> impl IntoElement {
    let on = app.field_enabled(f);
    let (is_ed, text) = field_display_text(app, f, true, "-");
    row()
        .id(("pnum", f as usize)).flex_none().w(px(72.)).h(px(30.)).px(px(9.)).rounded_md()
        .bg(rgb(bg_col)).border_1().border_color(rgb(if is_ed { accent() } else { LINE }))
        .justify_between().gap_1().when(on, |d| d.cursor_text())
        .child(mono(text, 13.0, FontWeight::MEDIUM, if on { TEXT } else { FAINT }))
        .child(mono("%", 11.5, FontWeight::NORMAL, if on { MUTED } else { FAINT }))
        .on_click(cx.listener(move |this, _, _, cx| { this.start_editing(f); cx.notify(); }))
}

#[allow(clippy::too_many_arguments)]
fn toggle_header(
    app: &Leiifa,
    cx: &mut Cx,
    title: &str,
    topic: Topic,
    toggle_id: &'static str,
    on: Option<bool>,
    enabled: bool,
    on_click: impl Fn(&mut Leiifa) + 'static,
) -> Div {
    row()
        .child(card_title(title, false, enabled).child(help(app, cx, topic, 0)))
        .child(div().flex_1())
        .child(div().id(toggle_id).when(enabled, |d| d.cursor_pointer()).child(toggle(on, enabled)).on_click(cx.listener(move |this, _, _, cx| {
            on_click(this);
            cx.notify();
        })))
}

// ---------------------------------------------------------------- performance cards & pages

fn actuation_card(app: &Leiifa, cx: &mut Cx, full: bool) -> Div {
    let on = app.field_enabled(Field::Actuation);
    let (_, max, step) = app.range(Field::Actuation);
    let depth = app.value(Field::Actuation).thumb().unwrap_or(0.0);
    card()
        .child(card_title(if full { "Set actuation point" } else { "Actuation point" }, false, on).child(help(app, cx, Topic::Actuation, 0)))
        .child(body_text(
            if full { "How far a key must travel before it registers. Lower numbers react faster, though stray presses are more likely." }
            else { "Set how far selected keys must travel before they register." },
            on,
        ))
        .when(full && on, |d| {
            d.child(div().pt_1().child(caps_label("CHANGING ACTUATION POINT FOR")).child(txt(format!("{} {}", app.selected.len(), plural(app.selected.len(), "key", "keys")), 15.0, FontWeight::BOLD, accent())))
        })
        .child(
            row().gap_4().pt_2()
                .child(div().when(!on, |d| d.opacity(0.45)).child(app.art.picture(app.sel_switch(), 104.0, if on { depth } else { 0.0 })))
                .child(div().flex_1())
                .child(slider(app, Field::Actuation, true, 150.0, cx))
                .child(number_box(app, Field::Actuation, cx)),
        )
        .when(on, |d| d.child(mono(format!("Range 0.10 to {max:.2} mm · {step:.2} mm step"), 11.5, FontWeight::NORMAL, MUTED)))
}

fn rt_card(app: &Leiifa, cx: &mut Cx, title: &str, with_toggle: bool) -> Div {
    let has_sel = app.field_enabled(Field::RtPress);
    let enabled = app.rt_on();
    let live = has_sel && enabled == Some(true);
    let split = app.rt_split();
    let mut c = card();
    if with_toggle {
        c = c
            .child(toggle_header(app, cx, title, Topic::RapidTrigger, "rt-toggle", enabled, has_sel, |this| {
                let now = this.rt_on().unwrap_or(false);
                this.set_rt_on(!now);
            }))
            .child(body_text("When on, a key presses again as soon as it moves down and releases as soon as it moves up.", has_sel));
    } else {
        c = c.child(card_title(title, false, live).child(help(app, cx, Topic::RtSensitivity, 0)));
    }
    let rt_slider = |f: Field, cx: &mut Cx| div().flex().flex_1().min_w(px(60.)).when(!live, |d| d.opacity(0.5)).child(slider(app, f, false, 200.0, cx));
    c.child(
        row().pt_2()
            .child(row().gap_2().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(if live { TEXT } else { MUTED })).child("Separate press and release").child(help(app, cx, Topic::RtSplit, 0)))
            .child(div().flex_1())
            .child(div().id("rt-split").when(live, |d| d.cursor_pointer()).child(toggle(Some(live && split), live)).on_click(cx.listener(|this, _, _, cx| {
                if this.rt_on() == Some(true) { let s = this.rt_split(); this.set_rt_split(!s); cx.notify(); }
            }))),
    )
    .child(div().pt_2().child(caps_label(if split && live { "PRESS AGAIN AFTER MOVING DOWN" } else { "SENSITIVITY" })))
    .child(row().gap_3().child(rt_slider(Field::RtPress, cx)).child(number_box(app, Field::RtPress, cx)))
    .when(split && live, |d| {
        d.child(div().pt_1().child(caps_label("LET GO AFTER MOVING UP")))
            .child(row().gap_3().child(rt_slider(Field::RtRelease, cx)).child(number_box(app, Field::RtRelease, cx)))
    })
    .child(div().flex().gap_3().child(div().flex_1().flex().justify_between().child(chip("HIGH")).child(chip("LOW"))).child(div().flex_none().w(px(108.))))
}

fn competitive_card(app: &Leiifa, cx: &mut Cx) -> Div {
    let loaded = app.draft().is_some();
    card()
        .child(toggle_header(app, cx, "Competitive mode", Topic::Competitive, "comp", Some(app.competitive()), loaded, |this| {
            let on = this.competitive();
            this.set_competitive(!on);
        }))
        .child(body_text("Uses 0.01 mm steps for actuation and Rapid Trigger across the whole keyboard.", true))
}

fn false_touch_card(app: &Leiifa, cx: &mut Cx) -> Div {
    let loaded = app.draft().is_some();
    let on = app.draft().is_some_and(|d| d.false_touch);
    card().min_h(px(0.))
        .child(toggle_header(app, cx, "False-touch prevention", Topic::FalseTouch, "ftp", Some(on), loaded, |this| {
            let cur = this.draft().is_some_and(|d| d.false_touch);
            this.set_false_touch(!cur);
        }))
        .child(body_text("Smooths sensor readings near full press so desk bumps and switch wobble do not cause stray inputs.", true))
}

fn deadzone_card(app: &Leiifa, cx: &mut Cx) -> Div {
    card().min_h(px(0.))
        .child(card_title("Deadzone", false, true).child(help(app, cx, Topic::Deadzone, 0)))
        .child(body_text("Travel ignored across the whole keyboard at the top of rest and near full press.", true))
        .child(caps_label("AT THE TOP"))
        .child(row().gap_3().child(slider(app, Field::DzTop, false, 200.0, cx)).child(number_box(app, Field::DzTop, cx)))
        .child(caps_label("AT THE BOTTOM"))
        .child(row().gap_3().child(slider(app, Field::DzBottom, false, 200.0, cx)).child(number_box(app, Field::DzBottom, cx)))
}

fn live_card(app: &Leiifa, cx: &mut Cx) -> Div {
    let sel = !app.selected.is_empty();
    let mut c = card().child(card_title("Visual feedback", false, true).child(help(app, cx, Topic::VisualFeedback, 0)));
    if !app.conn.connected { return c.child(body_text("Connect the keyboard to see how far down your keys go.", false)); }
    c = c.child(body_text(
        if sel { "Press the selected keys to see how far down they go. The switch moves with your first selected key." }
        else { "Select keys, then press them to see how far down they go." },
        true,
    ));
    if let (Some(l), true) = (&app.live, sel) {
        let (first, types) = (*app.selected.iter().next().unwrap(), app.types());
        let d0 = l.get(first).map_or(0.0, |k| k.depth);
        let mut rows = col().gap_2().flex_1();
        for &i in app.selected.iter().take(6) {
            let d = l.get(i).map_or(0.0, |k| k.depth);
            let act = app.draft().map_or(0.0, |p| p.actuation[i]);
            let travel = types.and_then(|t| switches::get(t[i])).map_or(3.5, |s| s.travel_max);
            let down = d >= act && d > 0.05;
            let w = 150.0;
            rows = rows.child(
                row().gap_3().text_size(px(13.))
                    .child(div().w(px(56.)).font_weight(FontWeight::BOLD).child(madctl::draft::key_name(i)))
                    .child(
                        div().relative().w(px(w)).h(px(8.)).rounded_full().bg(rgb(TRACK))
                            .child(div().absolute().left_0().top_0().h(px(8.)).w(px((d / travel).clamp(0.0, 1.0) * w)).rounded_full().bg(rgb(if down { accent() } else { 0x8a8c93 })))
                            .child(div().absolute().top(px(-3.)).left(px((act / travel).clamp(0.0, 1.0) * w)).w(px(2.)).h(px(14.)).bg(rgb(TEXT))),
                    )
                    .child(mono_text(format!("{d:.2} mm")).w(px(66.)))
                    .when(down, |d| d.child(chip("PRESSED"))),
            );
        }
        if app.selected.len() > 6 { rows = rows.child(small_text(format!("+{} more keys selected", app.selected.len() - 6))); }
        c = c
            .child(row().gap_4().child(app.art.picture(types.map_or(4, |t| t[first]), 96.0, d0)).child(rows))
            .child(div().flex_1())
            .child(small_text(format!("White line = actuation point · {} readings", app.live_reads)));
    }
    c
}

fn quick(app: &Leiifa, cx: &mut Cx) -> impl IntoElement {
    div().flex().flex_wrap().gap_4().w_full()
        .child(actuation_card(app, cx, false).min_w(px(290.)))
        .child(rt_card(app, cx, "Rapid Trigger", true).min_w(px(290.)))
        .child(competitive_card(app, cx).min_w(px(290.)))
}

fn actuation(app: &Leiifa, cx: &mut Cx) -> impl IntoElement {
    col().gap_4().w_full()
        .child(div().flex().flex_wrap().gap_4().w_full().child(actuation_card(app, cx, true).min_w(px(300.))).child(live_card(app, cx).min_w(px(300.))))
        .child(div().flex().flex_wrap().gap_4().w_full().child(deadzone_card(app, cx).min_w(px(300.))).child(false_touch_card(app, cx).min_w(px(300.))))
}

fn rapid(app: &Leiifa, cx: &mut Cx) -> impl IntoElement {
    let has_sel = !app.selected.is_empty();
    div().flex().flex_wrap().gap_4().w_full()
        .child(
            card().min_w(px(290.))
                .child(toggle_header(app, cx, "Enable Rapid Trigger", Topic::RapidTrigger, "rt-toggle2", app.rt_on(), has_sel, |this| {
                    let now = this.rt_on().unwrap_or(false);
                    this.set_rt_on(!now);
                }))
                .child(body_text("Rapid Trigger presses and releases a key as soon as it changes direction, instead of at a fixed point. It starts working past the actuation point.", has_sel))
                .child(div().flex().gap_1().text_size(px(13.)).font_weight(FontWeight::BOLD).child("ON FOR").child(mono_text(format!("{}", app.rt_on_count())).text_color(rgb(accent()))).child("KEYS")),
        )
        .child(rt_card(app, cx, "Rapid Trigger sensitivity", false).min_w(px(290.)))
        .child(
            card().min_w(px(290.))
                .child(card_title("How it works", false, true))
                .child(body_text("Lower numbers react to smaller movements. With separate press and release, you set how far the key lifts to release and how far it moves down to press again.", true))
                .child(div().flex_1())
                .child(info_box("Rapid Trigger turns off when the key returns all the way to rest, so the actuation point still decides the first press.")),
        )
}

// ---------------------------------------------------------------- lighting

fn rgb_hex_u32(c: Rgb) -> u32 { ((c.r as u32) << 16) | ((c.g as u32) << 8) | (c.b as u32) }

struct EffectFamily { name: &'static str, look_label: &'static str, icon: &'static str, effects: &'static [Effect] }

const FAMILIES: &[EffectFamily] = &[
    EffectFamily { name: "Custom", look_label: "Custom", icon: glyph::FX_CUSTOM, effects: &[Effect::Custom] },
    EffectFamily { name: "Static", look_label: "Static look", icon: glyph::FX_STATIC, effects: &[Effect::Solid, Effect::Focus, Effect::GradientUpDown, Effect::GradientLeftRight] },
    EffectFamily { name: "Breathing", look_label: "Breathing look", icon: glyph::FX_BREATH, effects: &[Effect::Breathing, Effect::HueBreathing] },
    EffectFamily { name: "Wave", look_label: "Wave look", icon: glyph::FX_WAVE, effects: &[Effect::BandWhite, Effect::BandBright, Effect::HueWave, Effect::DigitalRain] },
    EffectFamily { name: "Cycle", look_label: "Cycle look", icon: glyph::FX_CYCLE, effects: &[Effect::RainbowCycle, Effect::RainbowPinwheel, Effect::RainbowPinwheels, Effect::PinwheelWhite, Effect::SpiralWhite, Effect::Christmas] },
    EffectFamily { name: "Reactive", look_label: "Reactive look", icon: glyph::FX_REACTIVE, effects: &[Effect::Reactive, Effect::ReactiveCross, Effect::FingertipRainbow] },
    EffectFamily { name: "Off", look_label: "Off", icon: glyph::FX_OFF, effects: &[Effect::Off] },
];

fn family_of(e: Effect) -> Option<&'static EffectFamily> { FAMILIES.iter().find(|f| f.effects.contains(&e)) }

const QUICK_SWATCHES: [[Rgb; 6]; 2] = [
    [Rgb::BLACK, PRESET_COLORS[8], PRESET_COLORS[7], PRESET_COLORS[6], PRESET_COLORS[5], PRESET_COLORS[2]],
    [PRESET_COLORS[0], PRESET_COLORS[1], PRESET_COLORS[3], PRESET_COLORS[4], PRESET_COLORS[9], Rgb::new(0xff, 0xff, 0xff)],
];

fn dropdown_trigger(app: &Leiifa, menu: LightMenu, label: String, bg_col: u32, enabled: bool, cx: &mut Cx) -> Stateful<Div> {
    let (open, store) = (app.light_menu == Some(menu), app.menu_bounds.clone());
    row()
        .id(("dd-trig", menu as usize)).relative().justify_between().gap_2().w_full().h(px(36.)).px_3().rounded_md()
        .bg(rgb(bg_col)).border_1().border_color(rgb(if open { accent() } else { LINE }))
        .when(!enabled, |d| d.opacity(0.45))
        .when(enabled, |d| d.cursor_pointer().hover(|s| s.border_color(rgb(if open { accent() } else { MUTED }))))
        .child(div().flex_1().min_w_0().text_size(px(13.)).text_color(rgb(if enabled { TEXT } else { FAINT })).whitespace_nowrap().overflow_hidden().child(label))
        .child(icon(if open { glyph::CHEV_UP } else { glyph::CHEV_DOWN }).size(px(16.)).text_color(rgb(MUTED)))
        .child(measure_bounds(move |b| { store.borrow_mut().insert(menu, b); }))
        .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            if enabled {
                this.light_menu = if this.light_menu == Some(menu) { None } else { Some(menu) };
                cx.notify();
            }
        }))
}

fn light_dropdown_overlay(app: &Leiifa, cx: &mut Cx, vw: f32, vh: f32) -> Option<AnyElement> {
    let menu = app.light_menu?;
    let b = app.menu_bounds.borrow().get(&menu).copied()?;
    let cur = app.draft().map(|d| d.light.effect);
    let items: Vec<Effect> = match menu {
        LightMenu::AllEffects => EFFECTS.iter().map(|i| i.effect).collect(),
        LightMenu::FamilyLook => cur.and_then(family_of).map(|f| f.effects.to_vec()).unwrap_or_default(),
    };
    if items.is_empty() { return None; }
    const M: f32 = 8.0;
    let w = f32::from(b.size.width).max(220.0);
    let (bx, by, bh) = (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.height));
    let max_h = 360.0f32;
    let est_h = (items.len() as f32 * 34.0 + 12.0).min(max_h);
    let below = by + bh + 6.0;
    let top = if below + est_h > vh - M { (by - 6.0 - est_h).max(M) } else { below };
    let left = bx.clamp(M, (vw - w - M).max(M));

    let rows = items.into_iter().map(|eff| {
        let (active, id) = (cur == Some(eff), eff.id() as usize);
        let r = row()
            .id(("dd-item", menu as usize * 64 + id)).justify_between().w_full().h(px(34.)).px_3().rounded_md().cursor_pointer()
            .text_size(px(13.)).font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
            .text_color(rgb(if active { accent() } else { TEXT })).child(eff.plain_name())
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.set_light_effect(eff);
                this.light_menu = None;
                cx.notify();
            }));
        if active { r.bg(rgb(PANEL_HI)) } else { fx::hover_bg(r, format!("dd-{}-{id}", menu as usize), None, PANEL_HI, true) }
    });

    Some(
        col()
            .id("light-dd-pop").absolute().left(px(left)).top(px(top)).w(px(w)).max_h(px(max_h)).overflow_y_scroll()
            .p(px(6.)).rounded_lg().bg(rgb(PANEL_HI)).border_1().border_color(rgb(LINE)).shadow_lg().occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .children(rows).into_any_element(),
    )
}

fn colours_card(app: &Leiifa, cx: &mut Cx) -> Div {
    let (loaded, locked) = (app.draft().is_some(), app.light_locked);
    let is_custom = app.draft().is_some_and(|d| d.light.effect == Effect::Custom);
    let info = app.draft().and_then(|d| d.light.effect.info());
    let target = if is_custom { ColorTarget::Paint } else { ColorTarget::Main };
    let enabled = loaded && !locked && (is_custom || info.is_some_and(|i| i.uses_color));
    let can_pick = loaded && !locked && is_custom && !app.selected.is_empty();

    let (tid, c, (h, s, v)) = (target as usize, app.color_value(target), app.color_hsv(target));
    let pure_hue = hsv_to_rgb(h, 1.0, 1.0);
    let (sv_bounds, hue_bounds) = (app.color_bounds.clone(), app.color_bounds.clone());
    let (white, white_clear) = (Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, Rgba { r: 1.0, g: 1.0, b: 1.0, a: 0.0 });
    let (black, black_clear) = (Rgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 }, Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 });

    let sv_pad = div()
        .id(("color-sv", tid)).relative().w_full().h(px(138.)).when(enabled, |d| d.cursor_crosshair())
        .child(
            div().absolute().inset_0().rounded_lg().overflow_hidden().bg(rgb(rgb_hex_u32(pure_hue)))
                .child(div().absolute().inset_0().bg(linear_gradient(90.0, linear_color_stop(white, 0.0), linear_color_stop(white_clear, 1.0)).color_space(ColorSpace::Srgb)))
                .child(div().absolute().inset_0().bg(linear_gradient(180.0, linear_color_stop(black_clear, 0.0), linear_color_stop(black, 1.0)).color_space(ColorSpace::Srgb))),
        )
        .child(measure_bounds(move |b| { sv_bounds.borrow_mut().insert((target, ColorPart::Sv), b); }))
        .child(div().absolute().left(relative(s.clamp(0.0, 1.0))).top(relative((1.0 - v).clamp(0.0, 1.0))).ml(px(-7.)).mt(px(-7.)).size(px(14.)).rounded_full().border_2().border_color(rgb(0xffffff)).bg(rgb(rgb_hex_u32(c))).shadow_md())
        .on_mouse_down(MouseButton::Left, cx.listener(move |this, e: &MouseDownEvent, _, cx| {
            if enabled { this.start_color_drag(target, ColorPart::Sv, e.position); cx.notify(); }
        }));

    let stops = [0xff0000u32, 0xffff00, 0x00ff00, 0x00ffff, 0x0000ff, 0xff00ff, 0xff0000];
    let hue_bar = row()
        .id(("color-hue", tid)).relative().flex_1().h(px(20.)).when(enabled, |d| d.cursor_pointer())
        .child(div().w_full().h(px(12.)).rounded_full().overflow_hidden().flex().children(stops.windows(2).map(|w| {
            div().flex_1().h_full().bg(linear_gradient(90.0, linear_color_stop(rgb(w[0]), 0.0), linear_color_stop(rgb(w[1]), 1.0)).color_space(ColorSpace::Srgb))
        })))
        .child(measure_bounds(move |b| { hue_bounds.borrow_mut().insert((target, ColorPart::Hue), b); }))
        .child(div().absolute().left(relative((h / 360.0).clamp(0.0, 1.0))).ml(px(-9.)).size(px(18.)).rounded_full().bg(rgb(0xffffff)).border_2().border_color(rgb(0xffffff)).shadow_md())
        .on_mouse_down(MouseButton::Left, cx.listener(move |this, e: &MouseDownEvent, _, cx| {
            if enabled { this.start_color_drag(target, ColorPart::Hue, e.position); cx.notify(); }
        }));

    let eyedropper = fx::hover_bg(
        icon_box(26.0).id("eyedropper").rounded_md().when(can_pick, |d| d.cursor_pointer())
            .child(icon(glyph::EYEDROPPER).size(px(18.)).text_color(rgb(if can_pick { TEXT } else { FAINT })))
            .on_click(cx.listener(move |this, _, _, cx| { if can_pick { this.pick_color_from_selected(); cx.notify(); } })),
        "eyedropper", None, PANEL_HI, can_pick,
    );

    let mode_btn = fx::hover_bg(
        row().id("color-mode").flex_none().gap_1().h(px(30.)).px(px(6.)).rounded_md().cursor_pointer()
            .text_size(px(13.)).font_weight(FontWeight::MEDIUM).text_color(rgb(if enabled { TEXT } else { FAINT }))
            .child(if app.color_hex_mode { "HEX" } else { "RGB" })
            .child(icon(glyph::CHEV_DOWN).size(px(14.)).text_color(rgb(MUTED)))
            .on_click(cx.listener(|this, _, _, cx| {
                this.color_hex_mode = !this.color_hex_mode;
                this.hex_editing = None;
                this.rgb_editing = None;
                cx.notify();
            })),
        "color-mode", None, PANEL_HI, enabled,
    );

    let value_inputs: AnyElement = if app.color_hex_mode {
        let editing = app.hex_editing.as_ref().filter(|(t, _)| *t == target).map(|(_, txt)| txt.clone());
        row()
            .id(("hex", tid)).flex_1().h(px(30.)).px_3().rounded_md().bg(rgb(FIELD))
            .border_1().border_color(rgb(if editing.is_some() { accent() } else { LINE }))
            .font_family(MONO_FONT).text_size(px(13.)).text_color(rgb(if enabled { TEXT } else { FAINT }))
            .when(enabled, |d| d.cursor_text())
            .child(editing.as_ref().map_or_else(|| c.to_string(), |t| format!("{t}|")))
            .on_click(cx.listener(move |this, _, _, cx| { if enabled { this.start_hex_editing(target); cx.notify(); } }))
            .into_any_element()
    } else {
        let chan_box = |ch: u8, lbl: &'static str, val: u8, cx: &mut Cx| {
            let editing = app.rgb_editing.as_ref().filter(|(t, k, _)| *t == target && *k == ch).map(|(_, _, txt)| txt.clone());
            row()
                .id(("rgb-ch", tid * 4 + ch as usize)).flex_1().min_w_0().h(px(30.)).px_2().rounded_md().bg(rgb(FIELD))
                .border_1().border_color(rgb(if editing.is_some() { accent() } else { LINE }))
                .justify_between().text_size(px(12.)).when(enabled, |d| d.cursor_text())
                .child(div().text_color(rgb(MUTED)).child(lbl))
                .child(mono_text(editing.as_ref().map_or_else(|| val.to_string(), |t| format!("{t}|"))).text_color(rgb(if enabled { TEXT } else { FAINT })))
                .on_click(cx.listener(move |this, _, _, cx| { if enabled { this.start_rgb_editing(target, ch); cx.notify(); } }))
        };
        div().flex().flex_1().min_w_0().gap(px(6.)).child(chan_box(0, "R", c.r, cx)).child(chan_box(1, "G", c.g, cx)).child(chan_box(2, "B", c.b, cx)).into_any_element()
    };

    let swatch_grid = col().gap(px(8.)).w_full().children(QUICK_SWATCHES.iter().enumerate().map(|(ri, r)| {
        row().justify_between().w_full().children(r.iter().enumerate().map(|(ci, &sw)| {
            let (active, is_black) = (enabled && c == sw, sw == Rgb::BLACK);
            div()
                .id(("swatch", tid * 32 + ri * 6 + ci)).size(px(32.)).flex_none().rounded_full().bg(rgb(rgb_hex_u32(sw))).border_2()
                .border_color(rgb(if active { accent() } else if is_black { 0x45464e } else { 0x000000 }))
                .when(!active && !is_black, |d| d.border_color(gpui::transparent_black()))
                .when(enabled, |d| d.cursor_pointer().hover(|s| s.border_color(rgb(TEXT))))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !enabled { return; }
                    this.hex_editing = None;
                    this.rgb_editing = None;
                    match target {
                        ColorTarget::Main => this.set_light_color(sw),
                        ColorTarget::Paint => this.set_paint_color(sw, true),
                    }
                    cx.notify();
                }))
        }))
    }));

    card()
        .flex_none().flex_basis(px(332.)).w(px(332.)).min_h(px(0.)).p_4().gap(px(10.))
        .child(row().gap_2().child(card_title("Colors", false, true)))
        .child(
            col().gap(px(10.)).w_full().when(!enabled, |d| d.opacity(0.45))
                .child(sv_pad)
                .child(row().gap_2().child(eyedropper).child(hue_bar))
                .child(row().gap_2().child(mode_btn).child(value_inputs))
                .child(col().gap(px(6.)).child(txt("QUICK COLORS", 11.0, FontWeight::BOLD, MUTED)).child(swatch_grid)),
        )
}

fn effects_card(app: &Leiifa, cx: &mut Cx) -> Div {
    let (loaded, locked) = (app.draft().is_some(), app.light_locked);
    let enabled = loaded && !locked;
    let cur_effect = app.draft().map(|d| d.light.effect);
    let cur_info = cur_effect.and_then(Effect::info);
    let cur_family = cur_effect.and_then(family_of);
    let uses_b = enabled && cur_info.is_none_or(|i| i.uses_brightness);
    let uses_s = enabled && cur_info.is_some_and(|i| i.uses_speed);
    let warn_bright = uses_b && app.draft().map_or(0, |d| lighting::brightness_percent(d.light.brightness)) >= BRIGHTNESS_WARN_PERCENT;
    let (is_custom, is_off) = (cur_effect == Some(Effect::Custom), cur_effect == Some(Effect::Off));
    let cur_label = cur_effect.map_or_else(|| "Connect keyboard".into(), Effect::plain_name);

    let notice = if warn_bright {
        Some(notice_row(WARN_BG, WARN_BORDER, glyph::WARNING, WARN, TEXT, format!("Brightness at or above {BRIGHTNESS_WARN_PERCENT}% may cause unstable behavior, including missed keypresses.")))
    } else if loaded && !is_custom && !is_off {
        Some(notice_row(FIELD, LINE_SUBTLE, glyph::INFO, MUTED, BODY, "Global effect active. Its color overrides per-key colors."))
    } else if loaded && is_custom {
        Some(notice_row(FIELD, LINE_SUBTLE, glyph::INFO, MUTED, BODY, "Select keys above and pick a color on the left to paint per-key lighting."))
    } else {
        None
    };

    let fam_rows = col().gap(px(6.)).w_full().children(FAMILIES.chunks(2).map(|chunk| {
        let mut r = div().flex().gap(px(6.)).w_full();
        for fam in chunk {
            let (active, first) = (cur_family.is_some_and(|f| f.name == fam.name), fam.effects[0]);
            let tile = row()
                .id(("fam", first.id() as usize)).gap_3().flex_1().min_w_0().h(px(34.)).px_3().rounded_lg()
                .when(!enabled, |d| d.opacity(0.45)).when(enabled, |d| d.cursor_pointer())
                .child(icon(fam.icon).size(px(18.)).text_color(rgb(if active { on_accent() } else { BODY })))
                .child(txt(fam.name, 14.0, if active { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM }, if active { on_accent() } else { TEXT }).whitespace_nowrap())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.light_locked && this.draft().is_some() {
                        this.light_menu = None;
                        if !this.draft().is_some_and(|d| fam.effects.contains(&d.light.effect)) { this.set_light_effect(first); }
                        cx.notify();
                    }
                }));
            r = r.child(if active { tile.bg(rgb(accent())) } else { fx::hover_bg(tile, format!("fam-{}", fam.name), None, PANEL_HI, enabled) });
        }
        if chunk.len() == 1 { r = r.child(div().flex_1().min_w_0()); }
        r
    }));

    let mut params = col().gap_4().w_full().flex_1().p_4().rounded_xl().bg(rgb(FIELD)).border_1().border_color(rgb(LINE_SUBTLE));
    if let Some(fam) = cur_family {
        let has_variants = fam.effects.len() > 1;
        if has_variants {
            params = params.child(col().gap_2().w_full().child(txt(fam.look_label, 13.0, FontWeight::NORMAL, BODY)).child(dropdown_trigger(app, LightMenu::FamilyLook, cur_label.clone(), PANEL, enabled, cx)));
        }
        if uses_s {
            params = params.child(col().gap_2().w_full().child(txt("Speed", 13.0, FontWeight::NORMAL, BODY)).child(row().gap_3().child(slider(app, Field::LightSpeed, false, 160.0, cx)).child(plain_number_box(app, Field::LightSpeed, PANEL, cx))));
        }
        if is_custom {
            let n = app.selected.len();
            params = params
                .child(txt(if n > 0 { format!("{n} {} selected. Pick a color on the left to paint them.", plural(n, "key", "keys")) } else { "Click or drag keys on the keyboard above, then pick a color on the left.".into() }, 13.0, FontWeight::NORMAL, BODY).line_height(px(19.)))
                .child(
                    row().gap_2()
                        .child(button("paint-apply", "Apply current color", enabled && n > 0).on_click(cx.listener(|this, _, _, cx| {
                            if !this.selected.is_empty() && !this.light_locked { this.paint_selected(this.paint_color); cx.notify(); }
                        })))
                        .child(button("paint-off", "Turn off", enabled && n > 0).on_click(cx.listener(|this, _, _, cx| {
                            if !this.selected.is_empty() && !this.light_locked { this.paint_selected(Rgb::BLACK); cx.notify(); }
                        }))),
                );
        } else if !has_variants && !uses_s {
            params = params.items_center().justify_center().child(txt("All lights are off.", 13.0, FontWeight::NORMAL, MUTED));
        }
    } else {
        params = params.items_center().justify_center().child(txt("Select an effect to configure it.", 13.0, FontWeight::NORMAL, MUTED));
    }

    card()
        .min_h(px(0.)).p_4().gap_3()
        .child(row().justify_between().gap_3().w_full().child(card_title("Effects", false, true)).child(small_text(format!("Current effect: {cur_label}"))))
        .child(
            col().gap_2().w_full()
                .child(txt("GLOBAL BRIGHTNESS", 12.0, FontWeight::BOLD, MUTED))
                .child(row().gap_3().h(px(36.)).w_full().when(!uses_b, |d| d.opacity(0.45)).child(slider(app, Field::LightBrightness, false, 200.0, cx)).child(number_box(app, Field::LightBrightness, cx))),
        )
        .children(notice)
        .child(
            div().flex().gap_4().w_full().flex_1()
                .child(col().gap_2().flex_1().min_w(px(280.)).child(txt("EFFECT SELECTION", 12.0, FontWeight::BOLD, MUTED)).child(div().w_full().flex_1().p_3().rounded_xl().bg(rgb(FIELD)).border_1().border_color(rgb(LINE_SUBTLE)).child(fam_rows)))
                .child(col().gap_2().flex_1().min_w(px(230.)).child(txt("EFFECT PARAMETERS", 12.0, FontWeight::BOLD, MUTED)).child(params)),
        )
}

fn lighting_page(app: &Leiifa, cx: &mut Cx) -> impl IntoElement {
    div().flex().gap_4().w_full().child(colours_card(app, cx)).child(effects_card(app, cx))
}

// ---------------------------------------------------------------- switch selector

fn switch_mode(app: &Leiifa, cx: &mut Cx) -> impl IntoElement {
    segmented_track().children([("sw-model", "By model", false), ("sw-type", "By type", true)].map(|(id, lbl, by_type)| {
        segmented_item(id, id.into(), lbl, app.switch_by_type == by_type).on_click(cx.listener(move |this, _, _, cx| {
            this.switch_by_type = by_type;
            cx.notify();
        }))
    }))
}

#[allow(clippy::too_many_arguments)]
fn switch_tile(app: &Leiifa, cx: &mut Cx, n: usize, w: f32, t: u8, top: String, name: &str, note: String) -> impl IntoElement {
    let enabled = !app.selected.is_empty() && app.draft().is_some() && !app.calibrating();
    let active = enabled && app.sel_switch_same() == Some(t);
    col()
        .id(("sw-tile", n)).items_center().gap(px(2.)).w(px(w)).px_2().py_3().rounded_lg()
        .border_1().border_color(rgb(if active { accent() } else { LINE }))
        .when(!enabled, |d| d.opacity(0.5)).when(enabled, |d| d.cursor_pointer())
        .child(div().pb_1().child(app.art.picture(t, 58.0, 0.0)))
        .child(txt(top, 12.0, FontWeight::NORMAL, MUTED))
        .child(txt(name.to_string(), 14.0, FontWeight::SEMIBOLD, TEXT).line_height(px(18.)).text_center())
        .child(txt(note, 12.0, FontWeight::NORMAL, MUTED).line_height(px(16.)).text_center())
        .on_click(cx.listener(move |this, _, _, cx| { this.set_switch_type(t); cx.notify(); }))
        .map(|d| if active { d.bg(rgb(PANEL_HI)) } else { fx::hover_bg(d, format!("sw-tile{n}"), None, PANEL_HI, enabled) })
}

fn travel_of(t: u8) -> f32 { switches::get(t).map_or(3.5, |s| s.travel_max) }

fn pick_card(app: &Leiifa, cx: &mut Cx) -> Div {
    let sel = !app.selected.is_empty() && app.draft().is_some();
    let tiles: Vec<AnyElement> = if app.switch_by_type {
        switches::writable_types().enumerate().map(|(n, st)| {
            switch_tile(app, cx, n, 120.0, st.id, format!("Type {}", st.id), switches::plain_name(st.id), format!("{:.1} mm", st.travel_max)).into_any_element()
        }).collect()
    } else {
        switches::MODELS.iter().enumerate().map(|(n, m)| {
            switch_tile(app, cx, 100 + n, 182.0, m.switch_type, format!("Type {} · {:.1} mm", m.switch_type, travel_of(m.switch_type)), m.name, m.note.into()).into_any_element()
        }).collect()
    };
    card().min_h(px(0.))
        .child(row().child(card_title("Pick your switch", false, true).child(help(app, cx, Topic::PickSwitch, 0))).child(div().flex_1()).child(switch_mode(app, cx)))
        .child(body_text("The keyboard converts each key sensor reading to millimeters using its switch type. Select the keys you swapped, then pick their switch.", true))
        .when(sel, |d| d.child(div().child(caps_label("CHANGING SWITCH FOR")).child(txt(format!("{} {}", app.selected.len(), plural(app.selected.len(), "key", "keys")), 15.0, FontWeight::BOLD, accent()))))
        .child(div().flex().flex_wrap().gap_3().pt_1().children(tiles))
        .child(small_text(if app.switch_by_type {
            "Firmware types 3 to 9 are listed here. Types 10 and 11 are excluded because of a Stock HE 1.01 firmware bug. Match your switch's total travel."
        } else {
            "Switch not listed? Use By type and match your switch's total travel."
        }))
}

fn calibrate_card(app: &Leiifa, cx: &mut Cx) -> Div {
    let cal_now = app.cal_status.as_ref().map(|st| LAYOUT.iter().filter(|k| st.get(proto::key_index(k.row as usize, k.col as usize)).is_some_and(|&b| b != 0)).count());
    let total = LAYOUT.len();
    let c = card()
        .flex_none().flex_basis(px(360.)).w(px(360.)).min_h(px(0.))
        .child(card_title("Calibration", false, true).child(help(app, cx, Topic::Calibration, 0)))
        .child(body_text("Records where each key rests and where it bottoms out. Run it after fitting new switches or changing switch types.", true))
        .child(
            row().gap_2()
                .child(dot(8.0, match cal_now { Some(n) if n == total => OK, Some(_) => WARN, None => FAINT }))
                .child(body_text(&cal_now.map_or("Calibrated now: unknown".into(), |n| format!("Calibrated now: {n} of {total} keys")), true)),
        );

    if let Some(cal) = &app.calib {
        let (n, left, is_preview) = (cal.progress.targets.len(), cal.progress.left(), cal.preview);
        let finishing = app.calibrating() && app.busy();
        let can = (is_preview || app.can_write()) && !finishing;
        let names: Vec<String> = left.iter().take(12).map(|&i| madctl::draft::key_name(i)).collect();
        return c
            .child(div().pt_1().child(caps_label("PRESSED ALL THE WAY DOWN")).child(txt(format!("{} of {n} {}", cal.progress.done(), plural(n, "key", "keys")), 22.0, FontWeight::BOLD, accent())))
            .child(small_text(format!("Running for {} s", cal.started.elapsed().as_secs())))
            .when(is_preview, |d| d.child(info_box("Preview mode started with --preview-calibration. Nothing is sent to the keyboard, even when you click Finish and save.")))
            .when(!left.is_empty(), |d| d.child(body_text(&format!("Still to press: {}{}", names.join(", "), if left.len() > names.len() { format!(" +{} more", left.len() - names.len()) } else { String::new() }), true)))
            .child(div().flex_1())
            .child(div().flex().child(primary("cal-finish", if finishing { "Saving..." } else { "Finish and save" }, can).on_click(cx.listener(move |this, _, _, cx| {
                if is_preview || this.can_write() { this.finish_calibration(cx); }
            }))))
            .child(small_text("Press each key slowly to the bottom, hold for about a second, and release. Repeat 2 to 3 times. There is no cancel button, so click Finish and save when done."))
            .when(!is_preview && !app.can_write(), |d| d.child(info_box("Writes are blocked because the keyboard is disconnected or its firmware is unverified, so Finish and save is disabled.")));
    }

    let keys = app.cal_keys();
    let partial = !app.selected.is_empty() && keys != crate::all_keys();
    let pending = app.unapplied_switch_keys();
    let ok = app.can_write() && !app.busy() && pending.is_empty() && app.draft().is_some();
    let lbl = if app.selected.is_empty() { "Calibrate all keys".into() } else { format!("Calibrate {} selected {}", keys.len(), plural(keys.len(), "key", "keys")) };
    c.child(div().flex_1())
        .when(!pending.is_empty(), |d| d.child(info_box("Apply your switch change first. The keyboard measures each key using the switch type currently saved on it.")))
        .child(div().flex().child(button("cal-start", &lbl, ok).on_click(cx.listener(|this, _, _, cx| {
            if this.can_write() && this.unapplied_switch_keys().is_empty() { this.ask_calibrate(); cx.notify(); }
        }))))
        .when(partial, |d| d.child(small_text("Stock HE 1.01 calibrates the full keyboard in one pass. Press unselected keys once before saving.")))
        .when(!app.selected.is_empty() && !partial, |d| d.child(small_text("All keys are selected, which matches Calibrate all keys.")))
        .when(app.selected.is_empty(), |d| d.child(small_text("Select keys to calibrate only those.")))
}

fn check_card(app: &Leiifa, cx: &mut Cx) -> Div {
    let c = card().min_h(px(0.))
        .child(row().gap_2().child(card_title("Check your switches", false, true).child(help(app, cx, Topic::CheckSwitches, 0))))
        .child(body_text("Press keys all the way down. Keys whose sensor swings past the factory range get a ! mark and may have a longer switch. Readings overlap between models, so check the switch manually.", true));
    let Some(types) = app.types() else { return c.child(body_text("Connect the keyboard to check your switches.", false)); };
    if app.calib.is_some() { return c.child(body_text("Paused while calibrating.", false)); }
    let keys: Vec<usize> = crate::all_keys().into_iter().collect();
    let measured = app.swing.measured(keys.iter().copied(), types);
    let flagged = app.swing.flagged(keys.iter().copied(), types);
    let c = c.child(
        row().gap_3()
            .child(caps_label(&format!("MEASURED {measured} OF {} KEYS", keys.len())))
            .child(div().flex_1())
            .child(button("swing-reset", "Start over", measured > 0).on_click(cx.listener(|this, _, _, cx| {
                this.swing = madctl::switch_check::SwingMeter::new();
                cx.notify();
            }))),
    );
    if flagged.is_empty() {
        c.child(small_text(if measured == 0 { "Nothing measured yet. Press a key to the bottom and let it come back up." } else { "No key reads like a longer switch so far." }))
    } else {
        c.child(div().flex().flex_wrap().gap_2().children(flagged.into_iter().map(|(i, swing)| {
            row().gap_2().px_3().py(px(5.)).rounded_md().bg(rgb(PANEL_HI)).text_size(px(13.))
                .child(icon_box(16.0).rounded_full().bg(rgb(WARN)).text_size(px(11.)).font_weight(FontWeight::BOLD).text_color(rgb(on_accent())).child("!"))
                .child(div().font_weight(FontWeight::BOLD).child(madctl::draft::key_name(i)))
                .child(div().text_color(rgb(MUTED)).child(format!("swing {swing} · set as {:.1} mm", travel_of(types[i]))))
        })))
        .child(small_text(format!("Factory switches usually swing about 1100-1300; above {} looks like a longer switch.", switches::LONG_SWING_HINT)))
    }
}

fn switch_page(app: &Leiifa, cx: &mut Cx) -> impl IntoElement {
    col().gap_4().w_full().child(div().flex().gap_4().w_full().child(pick_card(app, cx)).child(calibrate_card(app, cx))).child(check_card(app, cx))
}

// ---------------------------------------------------------------- general settings

#[allow(clippy::too_many_arguments)]
fn feature_switch_row(app: &Leiifa, cx: &mut Cx, id: &'static str, title: &'static str, desc: &'static str, topic: Topic, on: bool, loaded: bool, on_toggle: fn(&mut Leiifa)) -> Div {
    row()
        .justify_between().gap_4().p_3().rounded_lg().bg(rgb(FIELD)).border_1().border_color(rgb(LINE_SUBTLE))
        .child(col().gap(px(2.)).flex_1().min_w_0().child(row().gap_2().child(txt(title, 14.0, FontWeight::SEMIBOLD, TEXT)).child(help(app, cx, topic, 0))).child(small_text(desc)))
        .child(div().id(id).when(loaded, |d| d.cursor_pointer()).child(toggle(Some(on), loaded)).on_click(cx.listener(move |this, _, _, cx| {
            if this.draft().is_some() { on_toggle(this); cx.notify(); }
        })))
}

fn general(app: &Leiifa, cx: &mut Cx) -> impl IntoElement {
    let c = &app.conn;
    let verified = c.connected && !c.unverified();
    let device_name = if c.product.is_empty() { "MAD60 HE V2" } else { &c.product };

    let fw_val = if c.usb_mode == UsbMode::CustomLibhmk {
        let ver = app.libhmk.as_ref().and_then(|s| s.detected_release_version())
            .or_else(|| app.custom_fw_version.as_ref().map(|v| format!("v{v}")))
            .or_else(|| app.libhmk.as_ref().map(|s| format!("v{}.{:02}", s.version >> 8, s.version & 0xFF)));
        match ver {
            Some(v) => format!("LeiifaMLv2 {v}"),
            None => "LeiifaMLv2".into(),
        }
    } else if c.usb_mode == UsbMode::DuckBreadIap { "Update mode".into() }
    else if c.connected { format!("Stock HE {}", c.he_version) }
    else { "-".into() };

    let conn_val = if c.usb_mode == UsbMode::CustomLibhmk {
        match hmk_rate_label(app) {
            Some(rate) => format!("USB-C · {rate}"),
            None if app.libhmk_fetch_failed => "USB-C · Read failed".into(),
            None => "USB-C · Syncing...".into(),
        }
    } else if c.usb_mode == UsbMode::DuckBreadIap { "USB-C · Update mode".into() }
    else if c.connected { "USB-C · Connected".into() }
    else { "Disconnected".into() };

    let proto_val = if c.usb_mode == UsbMode::CustomLibhmk { "LeiifaMLv2 USB" }
    else if c.usb_mode == UsbMode::DuckBreadIap { "Factory recovery" }
    else if verified { "Stock HE 1.01" }
    else if c.connected { "Stock HE · Read-only" }
    else { "-" };

    let (pill_txt, pill_fg, pill_bg, pill_border, status_note) = if c.usb_mode == UsbMode::CustomLibhmk {
        ("● Connected and ready", OK, OK_BG, OK_BORDER, "Click Save in the toolbar to write pending changes.")
    } else if c.usb_mode == UsbMode::DuckBreadIap {
        ("● Update mode", WARN, WARN_BG, WARN_BORDER, "Ready in factory update mode. Choose a firmware slot below to install.")
    } else if !c.connected {
        ("● Disconnected", BAD, BAD_BG, BAD_BORDER, "Connect over USB-C and close any web configurator tab so the app detects your keyboard.")
    } else if verified {
        ("● Connected and ready", OK, OK_BG, OK_BORDER, "Connected on Stock HE 1.01. Every write is read back to verify.")
    } else {
        ("● Read-only mode", WARN, WARN_BG, WARN_BORDER, "Unverified firmware version. Reading works, and you can enable writes below.")
    };

    let mut fw = card().min_w(px(280.))
        .child(row().justify_between().gap_3().child(card_title("Keyboard", false, true)).child(button("reconnect2", "Reconnect", true).on_click(cx.listener(|this, _, _, cx| this.reconnect(cx)))))
        .child(row().flex_wrap().gap_2().child(status_pill(pill_txt, pill_fg, pill_bg, pill_border)).child(small_text(status_note)))
        .child(col().w_full().pt_1().child(spec_row("Device", device_name.to_string())).child(spec_row("Firmware", fw_val)).child(spec_row("Connection", conn_val)).child(spec_row("Protocol", proto_val).border_b_0()));
    if c.unverified() {
        let ov = c.override_unverified;
        fw = fw
            .child(row().id("override").gap_3().pt_2().border_t_1().border_color(rgb(LINE_SUBTLE)).cursor_pointer().child(toggle(Some(ov), true)).child(body_text("Allow writes anyway", true)).on_click(cx.listener(move |this, _, _, cx| { this.set_override(!ov); cx.notify(); })))
            .child(small_text("Enable only if this firmware behaves like Stock HE 1.01. Save a backup first."));
    }

    let (loaded, feats) = (app.draft().is_some(), app.draft().map(|d| d.features).unwrap_or_default());
    type FeatDef<'a> = (&'a str, &'a str, &'a str, Topic, bool, fn(&mut Leiifa));
    let feat_defs: [FeatDef<'_>; 4] = [
        ("ft-nkro", "N-key rollover", "On allows unlimited simultaneous keys. Off uses 6-key rollover for older BIOS or KVM switches.", Topic::Nkro, feats.nkro, |t| t.drafts.edit(|d| d.features.nkro = !d.features.nkro)),
        ("ft-winlock", "Win Lock", "Disables the Windows key during games. Toggle on the keyboard with Fn + L-Win.", Topic::WinLock, feats.win_lock, |t| t.drafts.edit(|d| d.features.win_lock = !d.features.win_lock)),
        ("ft-mac", "Mac Mode", "Switches to Mac Base, swaps Win and Alt, and enables Mac shortcuts. Toggle with Fn + M.", Topic::MacMode, feats.mac_mode, |t| t.drafts.edit(|d| d.features.mac_mode = !d.features.mac_mode)),
        ("ft-wasd", "WASD and arrow swap", "Swaps W, A, S, and D with the arrow keys. Toggle with Fn + R-Shift.", Topic::WasdSwap, feats.wasd_swap, |t| t.drafts.edit(|d| d.features.wasd_swap = !d.features.wasd_swap)),
    ];
    let switches_card = card().min_h(px(0.))
        .child(row().justify_between().gap_2().child(card_title("Keyboard switches", false, true).child(help(app, cx, Topic::KeyboardSwitches, 0))))
        .child(body_text("Hardware toggles stored on the keyboard. Edits stay in your draft until you click Apply changes.", true))
        .child(col().gap_2().w_full().children(feat_defs.chunks(2).map(|pair| {
            div().flex().gap_3().w_full().children(pair.iter().map(|&(id, title, desc, topic, on, f)| {
                div().flex_1().min_w_0().child(feature_switch_row(app, cx, id, title, desc, topic, on, loaded, f))
            }))
        })));

    let cur_acc = accent();
    let editing = app.accent_hex_editing.clone();
    let theme_card = card().min_w(px(280.)).min_h(px(200.))
        .child(card_title("Appearance and theme", false, true))
        .child(body_text("Customize the keyboard color and app accent color.", true))
        .child(row().justify_between().gap_3().child(caps_label("KEYBOARD LOOK")).child(look_switch(app, "gen", cx)))
        .child(caps_label("ACCENT COLOR"))
        .child(row().justify_between().w_full().children(ACCENT_PRESETS.iter().enumerate().map(|(i, &(_name, hex))| {
            div()
                .id(("acc-sw", i)).size(px(28.)).flex_none().rounded_full().bg(rgb(hex)).border_2()
                .border_color(if cur_acc == hex { rgb(TEXT).into() } else { gpui::transparent_black() })
                .cursor_pointer().hover(|s| s.border_color(rgb(TEXT)))
                .on_click(cx.listener(move |this, _, _, cx| { this.accent_hex_editing = None; set_accent(hex); cx.notify(); }))
        })))
        .child(
            row().gap_2().w_full()
                .child(div().size(px(22.)).flex_none().rounded_md().bg(rgb(cur_acc)).border_1().border_color(rgb(LINE)))
                .child(
                    row().id("acc-hex-input").flex_1().h(px(30.)).px_3().rounded_md().bg(rgb(FIELD))
                        .border_1().border_color(rgb(if editing.is_some() { accent() } else { LINE }))
                        .font_family(MONO_FONT).text_size(px(12.)).text_color(rgb(TEXT)).cursor_text()
                        .child(editing.as_ref().map_or_else(|| format!("#{cur_acc:06X}"), |t| format!("{t}|")))
                        .on_click(cx.listener(move |this, _, _, cx| { this.accent_hex_editing = Some(format!("#{cur_acc:06X}")); cx.notify(); })),
                )
                .child(button("acc-reset", "Default", cur_acc != DEFAULT_ACCENT).on_click(cx.listener(|this, _, _, cx| {
                    this.accent_hex_editing = None;
                    set_accent(DEFAULT_ACCENT);
                    cx.notify();
                }))),
        );

    let fw_switcher = firmware_switcher_card(app, cx);
    let top_row = div().flex().flex_wrap().gap_4().w_full().child(fw).child(theme_card);

    if c.usb_mode == UsbMode::CustomLibhmk {
        col().gap_4().w_full()
            .child(top_row)
            .child(board_health_card(app, cx))
            .child(profile_names_card(app, cx))
            .child(libhmk_control_card(app, cx))
            .child(fw_switcher)
    } else {
        col().gap_4().w_full().child(top_row).child(fw_switcher).child(switches_card)
    }
}

fn board_health_card(app: &Leiifa, cx: &mut Cx) -> Div {
    let busy = app.busy() || app.calibrating();
    let Some(st) = &app.libhmk else {
        return panel_box()
            .child(card_title("Board health", false, true))
            .child(body_text("Reading keyboard sensors...", true));
    };
    let Some(h) = &st.health else {
        return panel_box()
            .child(card_title("Board health", false, true))
            .child(info_box("Live temperature and scan speed require LeiifaMLv2 v2.11 or newer. Update in General settings, then Firmware."));
    };

    let temp = h.temp_c();
    let (temp_lbl, t_fg, t_bg, t_border) = if temp < 42.0 {
        ("Cool", OK, OK_BG, OK_BORDER)
    } else if temp < 55.0 {
        ("Normal", OK, OK_BG, OK_BORDER)
    } else if temp < 68.0 {
        ("Warm", WARN, WARN_BG, WARN_BORDER)
    } else {
        ("Hot", BAD, BAD_BG, BAD_BORDER)
    };

    let vdda = h.vdda_v();
    let low_power = h.brownout_active || vdda < 3.05;
    let (p_lbl, p_fg, p_bg, p_border) = if low_power {
        ("Low power", WARN, WARN_BG, WARN_BORDER)
    } else {
        ("Healthy", OK, OK_BG, OK_BORDER)
    };
    let power_val = if h.brownout_active {
        format!("{vdda:.2} V · Low power, RGB dimmed")
    } else if vdda < 3.05 {
        format!("{vdda:.2} V · Low power")
    } else {
        format!("{vdda:.2} V · Healthy")
    };

    let scan_val = match st.measured_scan_hz {
        Some(hz) if hz.is_finite() && hz > 0.0 => format!("{} Hz", format_thousands(hz.round() as u64)),
        _ if app.health_busy => "Measuring...".into(),
        _ => "Click Refresh reading to measure".into(),
    };

    let mut rows_col = col()
        .w_full()
        .pt_1()
        .child(spec_row("Chip temperature", format!("{temp:.1} °C · {temp_lbl}")))
        .child(spec_row("3.3 V sensor rail", power_val))
        .child(spec_row("Live scan speed", scan_val));

    if let Some(ext) = h.ext {
        let sof_val = if ext.sof_locked_now() {
            format!("Locked · {} µs scan→USB · {:.1} µs jitter", ext.scan_to_usb_us, ext.sof_jitter_us())
        } else {
            format!("Unlocked · {:.1} µs jitter", ext.sof_jitter_us())
        };
        let rail_floor_val = format!(
            "{:.3} V min · {} PVM {} · {:.4}× gain",
            ext.min_vdda_v(),
            ext.pvm_brownout_count,
            plural(ext.pvm_brownout_count as usize, "trip", "trips"),
            ext.vdda_scale()
        );
        let wear_temp_val = format!(
            "{} WL {} · {:+} ppm NdFeB · {}/{} T2 muxes",
            ext.wl_erase_count,
            plural(ext.wl_erase_count as usize, "erase", "erases"),
            ext.thermal_span_ppm,
            ext.active_prio_muxes,
            madctl::libhmk::PERF_MAX_PRIORITY_MUXES
        );
        rows_col = rows_col
            .child(spec_row("Processor speed", format!("{} MHz · Low-power sleep active", h.sysclk_mhz)))
            .child(spec_row("USB 8K SOF sync", sof_val))
            .child(spec_row("Session rail floor", rail_floor_val))
            .child(spec_row("Flash wear & thermal", wear_temp_val).border_b_0());
    } else {
        rows_col = rows_col
            .child(spec_row("Processor speed", format!("{} MHz · Low-power sleep active", h.sysclk_mhz)).border_b_0());
    }

    let low_floor = h.ext.is_some_and(|e| e.min_vdda_mv > 0 && e.min_vdda_mv < 3220);
    let mag_warn = h.ext.is_some_and(|e| e.magnetic_anomaly());
    let wl_ram_warn = h.ext.is_some_and(|e| e.wl_ram_fallback());

    panel_box()
        .child(
            row()
                .justify_between()
                .gap_3()
                .child(card_title("Board health", false, true))
                .child(
                    button(
                        "hmk-health-refresh",
                        if app.health_busy { "Measuring..." } else { "Refresh reading" },
                        !busy && !app.health_busy,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.refresh_board_health(cx))),
                ),
        )
        .child(
            row()
                .flex_wrap()
                .gap_2()
                .child(status_pill(format!("● {temp_lbl} · {temp:.1} °C"), t_fg, t_bg, t_border))
                .child(status_pill(format!("● Power: {p_lbl}"), p_fg, p_bg, p_border))
                .when(h.ext.is_some_and(|e| e.sof_locked_now()), |d| {
                    d.child(status_pill("● 8K SOF Locked", OK, OK_BG, OK_BORDER))
                })
                .when(h.ext.is_some_and(|e| e.tournament_active()), |d| {
                    d.child(status_pill("● Tournament Safe", OK, OK_BG, OK_BORDER))
                })
                .child(small_text("Live readings from your keyboard. Normal temperatures stay below 55 °C, and steady USB power sits near 3.30 V.")),
        )
        .child(rows_col)
        .when(h.brownout_active, |d| {
            d.child(info_box("USB voltage dipped slightly, so the keyboard dimmed its LEDs to keep key inputs steady. Plugging directly into a motherboard USB port usually fixes this."))
        })
        .when(!h.brownout_active && low_floor, |d| {
            d.child(info_box("Session 3.3 V floor dipped below 3.22 V. Use a direct motherboard USB port or shorter cable for maximum 0.01 mm precision."))
        })
        .when(mag_warn, |d| {
            d.child(info_box("Magnetic anomaly detected during boot calibration. Keep phones or desk magnets away from the board and recalibrate affected keys."))
        })
        .when(wl_ram_warn, |d| {
            d.child(info_box("Flash wear-leveling entered RAM-only protection due to low voltage on boot. Check your USB port before saving settings."))
        })
}

fn profile_names_card(app: &Leiifa, cx: &mut Cx) -> Div {
    let active_p = app.libhmk.as_ref().map(|s| s.profile as usize).unwrap_or(0).min(3);
    let rows = col().gap_2().w_full().children((0..4usize).map(|p| {
        let (glow, is_active) = (crate::libhmk_ui::profile_glow_color(p), p == active_p);
        let editing = app.profile_editing.as_ref().filter(|(idx, _)| *idx == p).map(|(_, t)| t.clone());
        let cur_ic = app.profile_meta[p].icon_idx % PROFILE_ICONS.len();
        let name_el: AnyElement = if let Some(draft) = editing {
            row().id(("gen-prof-in", p)).w(px(176.)).h(px(30.)).px_2().rounded_md().bg(rgb(PANEL))
                .border_1().border_color(rgb(accent())).text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(TEXT))
                .child(format!("{draft}|")).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).into_any_element()
        } else {
            row().id(("gen-prof-lbl", p)).w(px(176.)).h(px(30.)).px_2().rounded_md().bg(rgb(PANEL))
                .border_1().border_color(rgb(LINE)).justify_between().cursor_text().hover(|s| s.border_color(rgb(accent())))
                .child(txt(app.profile_name(p).to_string(), 13.0, FontWeight::SEMIBOLD, TEXT))
                .child(txt("Edit", 10.5, FontWeight::NORMAL, MUTED))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, _, cx| { this.start_profile_rename(p); cx.notify(); }))
                .into_any_element()
        };
        let icon_picks = row().gap_1().children(PROFILE_ICONS.iter().enumerate().map(|(i, &(_lbl, g))| {
            let on = cur_ic == i;
            icon_box(28.0)
                .id(("gen-prof-ic", p * 16 + i)).rounded_md().cursor_pointer()
                .bg(rgb(if on { accent() } else { PANEL })).border_1().border_color(rgb(if on { accent() } else { LINE }))
                .child(icon(g).size(px(14.)).text_color(rgb(if on { on_accent() } else { BODY })))
                .on_click(cx.listener(move |this, _, _, cx| { this.set_profile_icon(p, i); cx.notify(); }))
        }));
        row()
            .justify_between().gap_3().px_3().py_2().rounded_lg().bg(rgb(FIELD)).border_1().border_color(rgb(if is_active { glow } else { LINE }))
            .child(row().gap_2().child(dot(9.0, glow)).child(txt(format!("P{}", p + 1), 13.0, FontWeight::BOLD, if is_active { TEXT } else { BODY }).w(px(28.))).child(name_el))
            .child(icon_picks)
    }));

    panel_box()
        .child(card_title("Profile names and icons", false, true).child(help(app, cx, Topic::CustomProfiles, 3)))
        .child(body_text("Give each onboard profile a custom name and icon. Saved on this PC.", true))
        .child(rows)
}

// ---------------------------------------------------------------- about

fn resolve_doc_path(rel: &str) -> Option<std::path::PathBuf> {
    let direct = std::path::PathBuf::from(rel);
    if direct.exists() { return Some(direct); }
    std::env::current_exe().ok()?.ancestors().skip(1).take(4).map(|a| a.join(rel)).find(|p| p.exists())
}

fn kbd_pill(key: &str) -> Div {
    mono(key.to_string(), 11.0, FontWeight::MEDIUM, TEXT)
        .px(px(7.)).py(px(2.)).rounded_md().bg(rgb(FIELD)).border_1().border_color(rgb(LINE)).whitespace_nowrap()
}

fn shortcut_row(action: &str, keys: &[&'static str], last: bool) -> Div {
    let pills = row().flex_none().gap(px(4.)).children(keys.iter().map(|&tok| {
        if tok == "+" || tok == "/" { txt(tok, 10.5, FontWeight::NORMAL, FAINT) } else { kbd_pill(tok) }
    }));
    row().justify_between().gap_3().py(px(7.)).when(!last, |d| d.border_b_1().border_color(rgb(LINE_SUBTLE)))
        .child(txt(action.to_string(), 12.5, FontWeight::NORMAL, BODY)).child(pills)
}

fn about(app: &Leiifa, cx: &mut Cx) -> impl IntoElement {
    let _ = APP_DESCRIPTION;
    let c = &app.conn;
    let (is_custom, is_iap) = (c.usb_mode == UsbMode::CustomLibhmk, c.usb_mode == UsbMode::DuckBreadIap);
    let is_1k = is_custom && app.libhmk.as_ref().is_some_and(|s| !s.options.high_polling_rate_enabled);

    let (mode_txt, mode_fg, mode_bg, mode_border) = if is_custom {
        (if is_1k { "● LeiifaMLv2 1 kHz" } else { "● LeiifaMLv2 8 kHz" }, OK, OK_BG, OK_BORDER)
    } else if is_iap { ("● Update mode", WARN, WARN_BG, WARN_BORDER) }
    else if c.connected { ("● Stock HE 1.01", OK, OK_BG, OK_BORDER) }
    else { ("● Offline", MUTED, FIELD, LINE) };

    let scan_polling: String = if is_custom {
        let usb = if is_1k { "1 kHz USB" } else { "8 kHz USB" };
        if let Some(hz) = app.libhmk.as_ref().and_then(|s| s.measured_scan_hz).filter(|hz| hz.is_finite() && *hz > 0.0) {
            format!("{} Hz Hall · {usb}", format_thousands(hz.round() as u64))
        } else {
            format!("Zero-bleed Hall · {usb}")
        }
    } else if c.connected {
        "4 kHz Hall · 8 kHz USB".into()
    } else {
        "Zero-bleed Hall · 8 kHz USB".into()
    };

    let fw_version = if is_custom {
        app.libhmk.as_ref().and_then(|s| s.detected_release_version()).map(|v| format!("LeiifaMLv2 {v}"))
            .or_else(|| app.custom_fw_version.as_ref().map(|v| format!("LeiifaMLv2 v{v}")))
            .or_else(|| app.libhmk.as_ref().map(|s| format!("LeiifaMLv2 v{}.{:02}", s.version >> 8, s.version & 0xFF)))
            .unwrap_or_else(|| "LeiifaMLv2".into())
    } else if is_iap { "Update mode".into() }
    else if c.connected { format!("Stock HE {}", c.he_version) }
    else { "Not connected".into() };

    let hero_card = card().flex_none().flex_basis(Length::Auto).w_full().p_5().child(
        row().justify_between().gap_4().w_full()
            .child(
                row().gap_4().flex_1().min_w_0()
                    .child(icon_box(50.0).rounded_xl().bg(rgb(FIELD)).border_1().border_color(rgb(LINE)).child(icon(glyph::LEIIFA_MARK).size(px(28.)).text_color(rgb(accent()))))
                    .child(
                        col().gap(px(4.)).flex_1().min_w_0()
                            .child(
                                row().gap_2()
                                    .child(txt(APP_NAME, 20.0, FontWeight::BOLD, TEXT).whitespace_nowrap())
                                    .child(mono(format!("v{APP_VERSION}"), 11.0, FontWeight::MEDIUM, BODY).flex_none().px_2().py(px(2.)).rounded_full().bg(rgb(FIELD)).border_1().border_color(rgb(LINE)).whitespace_nowrap())
                                    .child(status_pill(mode_txt, mode_fg, mode_bg, mode_border)),
                            )
                            .child(txt("Desktop configurator for the MAD60 HE V2", 13.0, FontWeight::NORMAL, MUTED)),
                    ),
            )
            .child(status_pill("Local · Offline", MUTED, FIELD, LINE)),
    );

    let spec_card = |title: &str, r1: (&str, String), r2: (&str, String), r3: (&str, String)| {
        card().flex_1().min_w_0().gap_2().child(card_title(title, false, true)).child(
            col().w_full().child(spec_row(r1.0, r1.1)).child(spec_row(r2.0, r2.1)).child(spec_row(r3.0, r3.1).border_b_0()),
        )
    };
    let specs_grid = div().flex().flex_none().gap_4().w_full()
        .child(spec_card("Hardware", ("Keyboard", "MAD60 HE V2".into()), ("Keyboard chip", "Artery AT32F405RCT7".into()), ("Scan and polling", scan_polling)))
        .child(spec_card("System", ("Firmware version", fw_version), ("Profiles", if is_custom { "4 onboard" } else { "1 onboard" }.into()), ("Local storage", r"%APPDATA%\Leiifa60-HE".into())));

    let shortcut_col = |items: &[(&str, &[&'static str])]| {
        col().flex_1().min_w_0().children(items.iter().enumerate().map(|(i, &(act, keys))| shortcut_row(act, keys, i + 1 == items.len())))
    };
    let shortcuts_card = card().flex_none().flex_basis(Length::Auto).w_full().gap_3()
        .child(card_title("Keyboard shortcuts", false, true))
        .child(
            div().flex().gap_6().w_full()
                .child(shortcut_col(&[
                    ("Switch keyboard page", &["Alt", "+", "1..6"]),
                    ("Undo / redo edit", &["Ctrl", "+", "Z", "/", "Y"]),
                    ("Save to keyboard", &["Ctrl", "+", "S"]),
                    ("Select all keys", &["Ctrl", "+", "A"]),
                ]))
                .child(shortcut_col(&[
                    ("Close popup / deselect", &["Esc"]),
                    ("Reset key binding", &["Right-click"]),
                    ("Step actuation / RT", &["[", "/", "]"]),
                    ("Cycle focus region", &["Tab"]),
                ])),
        );

    const GUIDE_META: [(&str, Page); 6] = [
        (glyph::RAPID, Page::Quick), (glyph::SWITCH, Page::Switch), (glyph::LIGHT, Page::Lighting),
        (glyph::REMAP, Page::Remap), (glyph::ADVANCED, Page::Advanced), (glyph::BACKUP, Page::Backups),
    ];
    let ref_rows = col().gap_2().w_full().children(GUIDES.chunks(3).enumerate().map(|(row_idx, chunk)| {
        div().flex().gap_2().w_full().children(chunk.iter().enumerate().map(|(col_idx, g)| {
            let idx = row_idx * 3 + col_idx;
            let _ = g.bullets;
            let (ic, target_page) = GUIDE_META.get(idx).copied().unwrap_or((glyph::INFO, Page::Quick));
            let tile = col()
                .id(("about-ref", idx)).gap(px(4.)).flex_1().min_w_0().p_3().rounded_lg()
                .border_1().border_color(rgb(LINE_SUBTLE)).cursor_pointer().hover(|s| s.border_color(rgb(LINE)))
                .child(row().justify_between().gap_2().child(row().gap_2().min_w_0().child(icon(ic).size(px(14.)).text_color(rgb(accent()))).child(txt(g.title, 12.5, FontWeight::SEMIBOLD, TEXT))).child(txt(">", 11.5, FontWeight::NORMAL, FAINT).flex_none()))
                .child(txt(g.summary, 11.5, FontWeight::NORMAL, MUTED).line_height(px(16.)))
                .on_click(cx.listener(move |this, _, _, cx| { this.set_page(target_page); cx.notify(); }));
            fx::hover_bg(tile, format!("about-ref-{idx}"), Some(FIELD), PANEL_HI, true)
        }))
    }));

    const DOCS: [(&str, &str); 5] = [
        ("Performance", "docs/performance.md"), ("Lighting", "docs/lighting.md"),
        ("Keymap and macros", "docs/keymap-and-macros.md"), ("Advanced keys", "docs/advanced-keys-and-other.md"),
        ("Firmware map", "docs/firmware-map.md"),
    ];
    let doc_pills = row().gap_2().w_full().children(DOCS.iter().enumerate().map(|(i, &(title, path))| {
        let pill = row()
            .id(("doc-open", i)).flex_none().gap(px(6.)).px_3().py(px(6.)).rounded_md()
            .border_1().border_color(rgb(LINE_SUBTLE)).cursor_pointer().hover(|s| s.border_color(rgb(LINE)))
            .child(icon(glyph::DOC).size(px(13.)).text_color(rgb(MUTED)))
            .child(txt(title, 12.0, FontWeight::MEDIUM, BODY).whitespace_nowrap())
            .child(txt("↗", 11.0, FontWeight::NORMAL, FAINT))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(full) = resolve_doc_path(path) {
                    if let Err(e) = shell_open_target(&full.to_string_lossy()) {
                        this.toast(true, "Could not open document", vec![e], cx);
                    }
                } else {
                    this.toast(true, "Document not found", vec![format!("Could not find {path} next to the app or in the workspace.")], cx);
                }
                cx.notify();
            }));
        fx::hover_bg(pill, format!("doc-open-{i}"), Some(FIELD), PANEL_HI, true)
    }));

    let quick_ref_card = card().flex_none().flex_basis(Length::Auto).w_full().gap_3()
        .child(card_title("Quick reference", false, true))
        .child(ref_rows)
        .child(col().gap_2().pt_2().border_t_1().border_color(rgb(LINE_SUBTLE)).child(caps_label("LOCAL DOCUMENTATION")).child(doc_pills));

    col().gap_4().w_full().child(hero_card).child(specs_grid).child(shortcuts_card).child(quick_ref_card)
}

// ---------------------------------------------------------------- toasts + dialogs

fn toasts(app: &Leiifa, cx: &mut Cx) -> impl IntoElement {
    col().absolute().right(px(16.)).bottom(px(16.)).gap_2().w(px(320.)).children(app.toasts.iter().map(|t| {
        let id = t.id;
        div()
            .relative().flex().gap_3().p_3().rounded_lg().bg(rgb(PANEL_HI)).border_1().border_color(rgb(LINE)).shadow_lg()
            .child(
                col().flex_1().gap_1()
                    .child(row().gap_2().child(dot(8.0, if t.error { BAD } else { OK })).child(txt(t.title.clone(), 14.0, FontWeight::SEMIBOLD, TEXT)))
                    .children(t.lines.iter().map(|l| small_text(l.clone()))),
            )
            .child(div().id(("toast-x", id as usize)).cursor_pointer().child(icon(glyph::CLOSE).size(px(14.)).text_color(rgb(MUTED))).on_click(cx.listener(move |this, _, _, cx| {
                this.close_toast(id);
                cx.notify();
            })))
            .with_animation(("toast", id as usize), fx::anim(fx::MOVE_MS), |d, t| d.opacity(t).top(px(lerp(10.0, 0.0, t))))
    }))
}

fn dialog_shell(cx: &mut Cx, w: f32) -> (Stateful<Div>, Stateful<Div>) {
    let bg = row()
        .id("dialog-bg").absolute().inset_0().bg(rgba(0x000000aa)).justify_center().occlude()
        .on_click(cx.listener(|this, _, _, cx| { this.dialog = None; this.fw_confirm = None; cx.notify(); }));
    let body = col()
        .id("dialog").gap_3().w(px(w)).p_6().rounded_xl().bg(rgb(PANEL)).border_1().border_color(rgb(LINE))
        .on_click(|_, _, cx| cx.stop_propagation());
    (bg, body)
}

fn bullet_item(text: String) -> Div {
    div().flex().items_start().gap_2().child(div().pt(px(6.)).child(dot(6.0, accent()))).child(div().text_size(px(14.)).line_height(px(20.)).child(text))
}

fn calibrate_dialog(app: &Leiifa, cx: &mut Cx) -> Stateful<Div> {
    let (n, blocked) = (app.cal_targets.len(), !app.can_write());
    let partial = n != crate::all_keys().len();
    let (bg, body) = dialog_shell(cx, 600.0);
    let step = |num: &str, text: &str| {
        div().flex().items_start().gap_3()
            .child(icon_box(22.0).rounded_full().bg(rgb(PANEL_HI)).text_size(px(12.)).font_weight(FontWeight::BOLD).child(num.to_string()))
            .child(div().flex_1().min_w_0().text_size(px(14.)).line_height(px(20.)).text_color(rgb(BODY)).child(text.to_string()))
    };
    let title = if partial { format!("Calibrate {n} {}?", plural(n, "key", "keys")) } else { "Calibrate all keys?".into() };
    bg.child(
        body.child(card_title(&title, false, true))
            .child(body_text("Calibration records where each key rests and where it bottoms out.", false))
            .child(
                col().gap_2().py_1()
                    .child(step("1", "Click Start calibration. The keys to calibrate turn amber on the keyboard."))
                    .child(step("2", "Press each amber key slowly all the way down, hold for about a second, and release. Repeat 2 to 3 times per key. The key turns green once it passes 0.5 mm."))
                    .child(step("3", "Click Finish and save. The keyboard stores the measurements, and this app reads back which keys are calibrated.")),
            )
            .child(info_box("There is no cancel button once calibration starts. Click Finish and save to exit and store the measurements."))
            .when(partial, |d| d.child(info_box("Stock HE 1.01 calibrates the full keyboard in one pass while tracking your selected keys. Give unselected keys one full press before saving.")))
            .when(blocked, |d| d.child(info_box(if !app.conn.connected { "The keyboard is not connected, so calibration cannot start." } else { "This firmware has not been verified with Leiifa60 HE. Allow writes in General settings first." })))
            .child(
                row().gap_3().pt_2().child(div().flex_1())
                    .child(button("c-cancel", "Not now", true).on_click(cx.listener(|this, _, _, cx| { this.dialog = None; cx.notify(); })))
                    .child(primary("c-start", "Start calibration", !blocked && !app.busy()).on_click(cx.listener(move |this, _, _, cx| {
                        if !blocked && !this.busy() { this.start_calibration(cx); }
                    }))),
            ),
    )
}

fn review_dialog(app: &Leiifa, cx: &mut Cx) -> Stateful<Div> {
    let (changes, areas, c) = (app.drafts.changes(), app.drafts.dirty_areas(), &app.conn);
    let blocked = !c.connected || (c.unverified() && !c.override_unverified);
    let (bg, body) = dialog_shell(cx, 620.0);
    bg.child(
        body.child(card_title("Apply these changes?", false, true))
            .child(body_text("The app reads the keyboard first, writes only these values, then reads them back and shows what the keyboard stored.", false))
            .child(col().id("review-list").gap_2().py_2().max_h(px(300.)).overflow_y_scroll().children(changes.iter().map(|ch| bullet_item(ch.text.clone()))))
            .when(areas.contains(&madctl::draft::Area::SwitchType), |d| d.child(info_box("After applying, calibrate any key whose switch changed in Switch selector, then Calibration.")))
            .when(areas.contains(&madctl::draft::Area::CustomColors) && app.draft().is_some_and(|dr| dr.light.effect != Effect::Custom), |d| {
                d.child(info_box("Your effect is not set to Custom yet. These per-key colors will save to the keyboard and appear once you switch to Custom."))
            })
            .when(blocked, |d| d.child(info_box(if !c.connected { "The keyboard is not connected, so nothing can be written right now." } else { "This firmware has not been verified with Leiifa60 HE. Allow writes in General settings first." })))
            .child(
                row().gap_3().pt_2()
                    .child(button("d-revert", "Revert all", true).on_click(cx.listener(|this, _, _, cx| { this.revert(); this.dialog = None; cx.notify(); })))
                    .child(div().flex_1())
                    .child(button("d-cancel", "Keep editing", true).on_click(cx.listener(|this, _, _, cx| { this.dialog = None; cx.notify(); })))
                    .child(primary("d-apply", "Write to keyboard", !blocked && !app.busy()).on_click(cx.listener(move |this, _, _, cx| {
                        if !blocked && !this.busy() { this.apply(cx); }
                    }))),
            ),
    )
}

fn custom_review_dialog(app: &Leiifa, cx: &mut Cx) -> Stateful<Div> {
    let summary = app.libhmk_change_summary();
    let (locked, connected) = (app.busy() || app.calibrating(), app.conn.usb_mode == UsbMode::CustomLibhmk);
    let can_save = connected && !locked && app.libhmk_change_count() > 0;
    let lines: Vec<AnyElement> = if summary.is_empty() {
        vec![small_text("No unsaved changes.").into_any_element()]
    } else {
        summary.into_iter().map(|t| bullet_item(t).into_any_element()).collect()
    };
    let (bg, body) = dialog_shell(cx, 580.0);
    bg.child(
        body.child(card_title("Save changes to keyboard?", false, true))
            .child(body_text("Only the modified sections of your active LeiifaMLv2 profile are written to the keyboard and read back to confirm.", false))
            .child(col().id("custom-review-list").gap_2().py_2().max_h(px(300.)).overflow_y_scroll().children(lines))
            .when(!connected, |d| d.child(info_box("The keyboard is not connected in LeiifaMLv2 mode, so changes cannot be saved right now.")))
            .child(
                row().gap_3().pt_2()
                    .child(button("cd-revert", "Revert all", !locked).on_click(cx.listener(|this, _, _, cx| {
                        if !this.busy() && !this.calibrating() { this.libhmk_revert(); this.dialog = None; cx.notify(); }
                    })))
                    .child(div().flex_1())
                    .child(button("cd-cancel", "Keep editing", true).on_click(cx.listener(|this, _, _, cx| { this.dialog = None; cx.notify(); })))
                    .child(primary("cd-save", if app.libhmk_saving() { "Saving…" } else { "Save to keyboard" }, can_save).on_click(cx.listener(move |this, _, _, cx| {
                        if can_save && !this.busy() && !this.calibrating() { this.dialog = None; this.libhmk_save(cx); cx.notify(); }
                    }))),
            ),
    )
}

// ---------------------------------------------------------------- Firmware Switcher & libhmk Polling Rate

fn fw_slot_card(
    active: bool,
    title: impl Into<SharedString>,
    pill: Div,
    desc: &'static str,
    r1: (&'static str, impl Into<SharedString>),
    r2: (&'static str, impl Into<SharedString>),
    actions: Div,
) -> Div {
    col()
        .flex_1().min_w(px(280.)).gap_2().p_4().rounded_lg()
        .bg(rgb(if active { PANEL_HI } else { FIELD })).border_1().border_color(rgb(if active { accent() } else { LINE_SUBTLE }))
        .child(row().justify_between().gap_2().child(txt(title, 14.0, FontWeight::SEMIBOLD, TEXT)).child(pill))
        .child(small_text(desc))
        .child(col().pt_1().child(spec_row(r1.0, r1.1)).child(spec_row(r2.0, r2.1)))
        .child(div().flex_1())
        .child(div().pt_2().child(actions))
}

fn firmware_switcher_card(app: &Leiifa, cx: &mut Cx) -> Div {
    let mode = app.conn.usb_mode;
    let busy = app.busy() || app.calibrating();
    let custom_cand = app.fw_custom_best.as_ref();
    let (stock_found, custom_found) = (app.fw_slot_paths[0].is_some(), custom_cand.is_some());
    let default_cfg_saved = app.default_stock_backup_exists;
    let flashable = matches!(mode, UsbMode::StockHe101 | UsbMode::CustomLibhmk | UsbMode::DuckBreadIap);
    let (on_stock, on_custom) = (mode == UsbMode::StockHe101, mode == UsbMode::CustomLibhmk);
    let (can_switch_stock, can_switch_custom) = (!busy && stock_found && flashable && !on_stock, !busy && custom_found && flashable);

    let stock_pill = if on_stock { status_pill("ACTIVE", OK, OK_BG, OK_BORDER) }
    else if stock_found { status_pill("SAVED IN APP", OK, OK_BG, OK_BORDER) }
    else { status_pill("NOT IMPORTED", WARN, WARN_BG, WARN_BORDER) };

    let save_cfg_btn = || button("fw-stock-save-cfg", "Save Default Config", !busy).on_click(cx.listener(|this, _, _, cx| this.save_stock_default_config(cx)));
    let stock_actions = row().flex_wrap().gap_2()
        .map(|d| if !stock_found {
            d.child(primary("fw-stock-import", "Import Stock .bin…", !busy).on_click(cx.listener(|this, _, _, cx| this.import_stock_firmware(cx))))
                .when(on_stock, |d| d.child(save_cfg_btn()))
        } else {
            d.child(primary("fw-stock", if on_stock { "Running now" } else { "Switch to Stock" }, can_switch_stock).on_click(cx.listener(move |this, _, _, cx| {
                if can_switch_stock { this.ask_flash_firmware(FirmwareSlot::StockHe101, cx); }
            })))
            .when(on_stock, |d| d.child(save_cfg_btn()))
            .child(button("fw-stock-replace", "Replace .bin…", !busy).on_click(cx.listener(|this, _, _, cx| this.import_stock_firmware(cx))))
        });

    let best_ver = custom_cand.map(|c| c.parsed.version_string());
    let best_ver_key = custom_cand.map(|c| iap::bcd_version_key(c.parsed.ver_major, c.parsed.ver_minor));
    let board_ver_tag = app.libhmk.as_ref().and_then(|s| s.detected_release_version());
    let board_ver_key = board_ver_tag.as_deref().and_then(iap::parse_version_tag);
    let update_ready = on_custom && matches!((board_ver_key, best_ver_key), (Some(bk), Some(lk)) if bk < lk);
    let up_to_date = on_custom && matches!((board_ver_key, best_ver_key), (Some(bk), Some(lk)) if bk >= lk);

    let custom_pill = if update_ready {
        let from_tag = board_ver_tag.as_deref().unwrap_or("older");
        let to_ver = best_ver.as_deref().unwrap_or("");
        status_pill(format!("UPDATE READY ({from_tag} → v{to_ver})"), WARN, WARN_BG, WARN_BORDER)
    } else if up_to_date {
        status_pill("UP TO DATE", OK, OK_BG, OK_BORDER)
    } else if on_custom {
        status_pill("ACTIVE", OK, OK_BG, OK_BORDER)
    } else {
        status_pill("OPEN-SOURCE", MUTED, PANEL, LINE)
    };

    let custom_btn_lbl = if update_ready {
        format!("Update to v{}", best_ver.as_deref().unwrap_or(""))
    } else if up_to_date {
        format!("Reflash v{}", best_ver.as_deref().unwrap_or(""))
    } else if on_custom {
        match &best_ver {
            Some(v) => format!("Update / Reflash v{v}"),
            None => "Update / Reflash LeiifaMLv2".into(),
        }
    } else {
        match &best_ver {
            Some(v) => format!("Upgrade to LeiifaMLv2 v{v}"),
            None => "Upgrade to LeiifaMLv2".into(),
        }
    };

    let custom_actions = row()
        .flex_wrap()
        .gap_2()
        .child(
            primary("fw-custom", &custom_btn_lbl, can_switch_custom).on_click(cx.listener(move |this, _, _, cx| {
                if can_switch_custom { this.ask_flash_firmware(FirmwareSlot::CustomLibhmk, cx); }
            })),
        )
        .child(
            button("fw-custom-load", "Load .bin…", !busy && !app.update_dl_busy).on_click(cx.listener(|this, _, _, cx| {
                this.import_custom_firmware(cx);
            })),
        );

    let stock_card = fw_slot_card(
        on_stock, "Factory Stock (HE 1.01)", stock_pill,
        "Bring your own official MAD60 HE V2 stock .bin (not bundled). Your default Stock settings are saved locally in the app and auto-restored when switching back.",
        ("Stock Image", if stock_found { "Verified & stored in app" } else { "Import .bin to enable" }),
        ("Default Config", if default_cfg_saved { "Saved in app" } else { "Auto-saved before flash" }),
        stock_actions,
    );
    let custom_title = match &best_ver {
        Some(v) => format!("LeiifaMLv2 v{v}"),
        None => "LeiifaMLv2".into(),
    };
    let bundled_val = match custom_cand {
        Some(cand) => format!("v{} · {}", cand.parsed.version_string(), cand.source.short_label()),
        None => "Load .bin to enable".into(),
    };
    let custom_card = fw_slot_card(
        on_custom,
        custom_title,
        custom_pill,
        "8,000 Hz USB polling, full-fidelity 16 µs Hall settling (~4.55 kHz full-board), smooth zero-cliff 0.10 mm gate, Anti-Touch shield, Hyper-Tachyon 12–21 kHz priority keys, dark-room Static RGB, 4 profiles, Continuous RT, and Analog Gamepad.",
        ("Bundled Image", bundled_val),
        ("Safety", "Page-0 CRC32 · Bootloader untouched"),
        custom_actions,
    );

    let mut update_section = col()
        .gap_2()
        .pt_3()
        .border_t_1()
        .border_color(rgb(LINE_SUBTLE))
        .child(
            row()
                .flex_wrap()
                .justify_between()
                .gap_2()
                .w_full()
                .child(
                    row()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            button(
                                "fw-check-updates",
                                if app.update_check_busy { "Checking…" } else { "Check for Updates" },
                                !app.update_check_busy && !app.update_dl_busy,
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.check_github_updates(cx))),
                        )
                        .child(
                            button("fw-gh-releases", "Releases ↗", true).on_click(cx.listener(|this, _, _, cx| {
                                open_external_url(this, "GitHub Releases", GITHUB_RELEASES_URL, cx);
                            })),
                        ),
                )
                .child(small_text("On-demand GitHub check · Never runs in the background")),
        );

    match &app.update_status {
        Some(Ok(rel)) => {
            let newer_on_gh = matches!((rel.release_version, best_ver_key), (Some(rv), Some(lv)) if rv > lv)
                || (rel.release_version.is_some() && best_ver_key.is_none());
            if newer_on_gh {
                let rel_url = rel.release_url.clone();
                let asset_url = rel.firmware_asset_url.clone();
                let sub = if !rel.summary.is_empty() {
                    rel.summary.clone()
                } else {
                    rel.firmware_asset_name.as_deref().map(|n| format!("Firmware asset: {n}")).unwrap_or_default()
                };
                update_section = update_section.child(
                    row()
                        .flex_wrap()
                        .justify_between()
                        .gap_3()
                        .w_full()
                        .p_3()
                        .rounded_lg()
                        .bg(rgb(WARN_BG))
                        .border_1()
                        .border_color(rgb(WARN_BORDER))
                        .child(
                            col()
                                .gap(px(2.))
                                .flex_1()
                                .min_w(px(220.))
                                .child(txt(format!("New release {} available on GitHub", rel.tag), 13.0, FontWeight::SEMIBOLD, WARN))
                                .when(!sub.is_empty(), |d| d.child(small_text(sub))),
                        )
                        .child(
                            row()
                                .flex_wrap()
                                .gap_2()
                                .when_some(asset_url, |d, url| {
                                    let can_dl = !busy && !app.update_dl_busy;
                                    d.child(
                                        primary(
                                            "fw-gh-download",
                                            if app.update_dl_busy { "Downloading…" } else { "Download & Verify .bin" },
                                            can_dl,
                                        )
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if !this.update_dl_busy && !this.busy() && !this.calibrating() {
                                                this.download_github_firmware(url.clone(), cx);
                                            }
                                        })),
                                    )
                                })
                                .child(button("fw-gh-open-rel", "Open Release ↗", true).on_click(cx.listener(move |this, _, _, cx| {
                                    open_external_url(this, "GitHub Release", &rel_url, cx);
                                }))),
                        ),
                );
            } else {
                update_section = update_section.child(
                    row()
                        .gap_2()
                        .px_3()
                        .py(px(7.))
                        .rounded_lg()
                        .bg(rgb(OK_BG))
                        .border_1()
                        .border_color(rgb(OK_BORDER))
                        .child(dot(6.0, OK))
                        .child(txt(format!("You have the latest firmware ({}).", rel.tag), 12.5, FontWeight::MEDIUM, OK)),
                );
            }
        }
        Some(Err(err)) => {
            update_section = update_section.child(
                row()
                    .gap_2()
                    .px_3()
                    .py(px(7.))
                    .rounded_lg()
                    .bg(rgb(BAD_BG))
                    .border_1()
                    .border_color(rgb(BAD_BORDER))
                    .child(dot(6.0, BAD))
                    .child(txt(format!("Could not check GitHub: {err}"), 12.5, FontWeight::NORMAL, TEXT).flex_1().min_w_0()),
            );
        }
        None => {}
    }

    let usb_mode_display = if mode == UsbMode::CustomLibhmk { "LeiifaMLv2 (373B:1123)" } else { mode.label() };
    panel_box()
        .child(row().justify_between().gap_2().child(card_title("Firmware", false, true).child(help(app, cx, Topic::FirmwareUpdater, 0))).child(small_text(format!("USB mode: {usb_mode_display}"))))
        .child(body_text("Switch safely over USB-C without touching the 32 KB factory recovery bootloader. Your default Stock settings are saved locally in the app before flashing.", true))
        .when_some(app.fw_progress_text(), |d, msg| d.child(info_box(&msg)))
        .child(div().flex().flex_wrap().gap_3().w_full().child(stock_card).child(custom_card))
        .child(update_section)
}

fn libhmk_control_card(app: &Leiifa, cx: &mut Cx) -> Div {
    let busy = app.busy();
    let Some(st) = &app.libhmk else {
        return panel_box().child(card_title("Polling Rate", false, true).child(help(app, cx, Topic::PollingRate, 0))).child(body_text("Reading keyboard settings…", true));
    };
    let opts = st.options;
    let radio_row = |id: &'static str, lbl: &'static str, selected: bool, high: bool, cx: &mut Cx| {
        row()
            .id(id).gap_3().w_full().px_4().py(px(10.)).rounded_lg().when(!busy, |d| d.cursor_pointer())
            .bg(rgb(if selected { PANEL_HI } else { FIELD })).border_1().border_color(rgb(if selected { accent() } else { LINE }))
            .child(icon_box(16.0).rounded_full().border_2().border_color(rgb(if selected { accent() } else { MUTED })).when(selected, |d| d.child(dot(8.0, accent()))))
            .child(mono(lbl, 14.0, if selected { FontWeight::SEMIBOLD } else { FontWeight::NORMAL }, if selected { TEXT } else { BODY }))
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.busy() && opts.high_polling_rate_enabled != high {
                    let mut next = opts;
                    next.high_polling_rate_enabled = high;
                    this.libhmk_update_options(next, cx);
                }
            }))
    };

    panel_box().gap_4()
        .child(card_title("Polling Rate", false, true).child(help(app, cx, Topic::PollingRate, 0)))
        .child(body_text("Determines how often the keyboard reports to your PC. Higher polling rates reduce latency.", true))
        .child(col().gap_2().w_full().child(radio_row("hmk-pr-8k", "8000 Hz", opts.high_polling_rate_enabled, true, cx)).child(radio_row("hmk-pr-1k", "1000 Hz", !opts.high_polling_rate_enabled, false, cx)))
        .child(
            row().gap_3().pt_1()
                .child(button("hmk-reboot", "Reboot Keyboard", !busy).on_click(cx.listener(|this, _, _, cx| this.libhmk_reboot(cx))))
                .child(small_text("Reboot to apply polling rate changes without unplugging.")),
        )
}

fn flash_firmware_dialog(app: &Leiifa, cx: &mut Cx) -> Stateful<Div> {
    let (bg, body) = dialog_shell(cx, 560.0);
    let Some((slot, parsed, power)) = &app.fw_confirm else {
        return bg.child(body.child(card_title("No firmware selected", false, true)));
    };
    let ver = parsed.version_string();
    let kb_size = (parsed.payload.len() as f32 / 1024.0).round() as usize;
    let (has_recovery, power_str) = (parsed.page0_crc32.is_some(), power.clone());
    let is_stock = *slot == FirmwareSlot::StockHe101;
    let is_custom_update = !is_stock && app.conn.usb_mode == UsbMode::CustomLibhmk;
    let heading = if is_stock { format!("Switch back to Factory Stock (v{ver})?") }
    else if is_custom_update { format!("Update LeiifaMLv2 to v{ver}?") }
    else { format!("Upgrade to LeiifaMLv2 v{ver}?") };
    let fw_summary = if is_stock { format!("Factory Stock v{ver} ({kb_size} KB)") } else { format!("LeiifaMLv2 v{ver} ({kb_size} KB)") };

    let check_row = |lbl: &'static str, detail: String| {
        div().flex().items_start().gap_2()
            .child(div().pt(px(5.)).flex_none().child(dot(7.0, OK)))
            .child(col().gap(px(1.)).child(txt(lbl, 13.0, FontWeight::SEMIBOLD, TEXT)).child(small_text(detail)))
    };

    bg.child(
        body.child(card_title(&heading, false, true))
            .child(body_text("Everything passed safety checks. Your keyboard's built-in factory recovery stays untouched, so you can always switch back.", false))
            .child(
                col().gap_2().p_4().rounded_lg().bg(rgb(PANEL_HI)).border_1().border_color(rgb(LINE))
                    .child(check_row("Firmware file verified", fw_summary))
                    .when(has_recovery, |d| d.child(check_row("Built-in crash recovery", "Ready. Automatically recovers if anything goes wrong.".into())))
                    .child(check_row("Power & sleep protection", format!("{power_str} · PC sleep paused during update"))),
            )
            .child(info_box(if is_stock {
                "Keep the USB cable plugged in for about 5 seconds while updating. Your saved Stock settings will be restored automatically."
            } else if is_custom_update {
                "Keep the USB cable plugged in for about 3 seconds while updating. Your profiles, calibration, and lighting settings will stay saved."
            } else {
                "Keep the USB cable plugged in for about 3 seconds while updating. Your current Stock settings will be backed up first so you can switch back anytime."
            }))
            .child(
                row().gap_3().pt_2().child(div().flex_1())
                    .child(button("fw-cancel", "Cancel", true).on_click(cx.listener(|this, _, _, cx| {
                        this.fw_confirm = None;
                        this.dialog = None;
                        cx.notify();
                    })))
                    .child(primary("fw-go", if is_custom_update { "Update Keyboard" } else { "Install Firmware" }, !app.busy()).on_click(cx.listener(|this, _, _, cx| {
                        if !this.busy() { this.confirm_flash_firmware(cx); }
                    }))),
            ),
    )
}

#[cfg(test)]
mod tests {
    use super::is_allowed_external_url;

    #[test]
    fn external_url_allowlist_blocks_injection_and_untrusted_hosts() {
        assert!(is_allowed_external_url("https://github.com/Leiifa/Leiifa60-HE/releases/latest"));
        assert!(is_allowed_external_url("https://ko-fi.com/leiifa"));
        assert!(!is_allowed_external_url("https://github.com/Leiifa/Leiifa60-HE & calc.exe"));
        assert!(!is_allowed_external_url("https://github.com/a\r\n"));
        assert!(!is_allowed_external_url("http://github.com/Leiifa/Leiifa60-HE"));
        assert!(!is_allowed_external_url("https://evil.example/https://github.com/"));
        assert!(!is_allowed_external_url("cmd.exe"));
    }
}
