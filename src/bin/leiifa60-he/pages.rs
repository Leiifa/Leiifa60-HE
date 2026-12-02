//! Window layout (rail, sidebar, top bar, toasts, dialog) and the pages.
//! Kept as short as the reference: only what the MAD60 HE V2 really has.

use crate::fx::{self, lerp};
use crate::help::{GUIDES, Topic};
use crate::theme::*;
use crate::widgets::*;
use crate::{
    APP_DESCRIPTION, APP_NAME, APP_VERSION, BackupKind, ColorPart, ColorTarget, Dialog, Field, FocusArea, KeyGroup,
    Leiifa, LibhmkDragPayload, LightMenu, PROFILE_ICONS, Page, Val, hsv_to_rgb, keyboard, stock_backup_summary,
};
use gpui::{
    AnimationExt, AnyElement, BoxShadow, ColorSpace, Context, Div, FontWeight, Length, MouseButton, MouseDownEvent,
    Rgba, SharedString, Stateful, canvas, div, linear_color_stop, linear_gradient, point, prelude::*, px, relative, rgb,
    rgba,
};
use madctl::features::keymap::LAYOUT;
use madctl::features::lighting::{self, BRIGHTNESS_WARN_PERCENT, EFFECTS, Effect, PRESET_COLORS, Rgb};
use madctl::iap::{FirmwareSlot, UsbMode};
use madctl::proto;
use madctl::switches;

type Cx<'a> = Context<'a, Leiifa>;

/// Below this window width the sidebar turns into its compact (icons-only) form.
pub const FULL_SIDEBAR_MIN_W: f32 = 1440.0;
/// Below this the page can't fit even with the compact sidebar: show the
/// "window too small" screen instead of cutting the keyboard off.
pub const MIN_W: f32 = 960.0;
pub const MIN_H: f32 = 540.0;
/// Content column: fits cleanly on compact laptop viewports up to wide desktops.
const COL_MAX: f32 = 1180.0;
/// Width of the flush left navigation rail.
const RAIL_W: f32 = 56.0;

fn hmk_rate_label(app: &Leiifa) -> Option<&'static str> {
    app.libhmk
        .as_ref()
        .map(|s| if s.options.high_polling_rate_enabled { "8 kHz" } else { "1 kHz" })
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
    let sticky_hdr = div()
        .flex()
        .flex_col()
        .flex_none()
        .w_full()
        .child(top_bar(app, cx))
        .when(!banner_list.is_empty(), |d| {
            d.child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .w_full()
                    .px_5()
                    .pt_3()
                    .child(div().flex().flex_col().gap_2().w_full().max_w(px(COL_MAX)).children(banner_list)),
            )
        });
    let scroll_pane = div()
        .id("main")
        .flex()
        .flex_col()
        .items_center()
        .flex_1()
        .min_h_0()
        .w_full()
        .overflow_y_scroll()
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .flex_none()
                .gap_3()
                .w_full()
                .max_w(px(COL_MAX))
                .px_5()
                .pt_4()
                .pb_6()
                .child(page(app, cx, compact, content_w, height)),
        );
    let main = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .h_full()
        .child(sticky_hdr)
        .child(scroll_pane);
    // the sidebar's width slides between its compact and full form
    let target = sidebar_outer_w(compact);
    let from = if app.sb_anim == 0 { target } else { app.sb_from };
    let side = div().flex().flex_none().h_full().overflow_hidden().child(sidebar(app, cx, compact, forced, false)).with_animation(
        ("sb-w", app.sb_anim),
        fx::anim(fx::MOVE_MS),
        move |d, t| {
            let d = d.w(px(lerp(from, target, t)));
            // labels fade in as it opens
            if target > from { d.opacity(lerp(0.35, 1.0, t)) } else { d }
        },
    );
    let ov = app.ov_anim;
    let dlg = app.dlg_anim;
    let (vw, vh) = (width, height);
    shell
        .child(rail(app, cx))
        .child(side)
        .child(main)
        .when(overlay, |d| {
            d.child(
                // full sidebar on top of the page; click outside to close
                div()
                    .id("sb-overlay-bg")
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(RAIL_W))
                    .right_0()
                    .bg(rgba(0x00000066))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.sidebar_overlay = false;
                        cx.notify();
                    }))
                    .with_animation(("ov-bg", ov), fx::anim(fx::MOVE_MS), |d, t| d.opacity(t)),
            )
            .child(
                // clipped at the rail's edge, so it slides out from behind the rail
                div().absolute().top_0().bottom_0().left(px(RAIL_W)).w(px(sidebar_outer_w(false))).overflow_hidden().flex().child(
                    div()
                        .relative()
                        .flex()
                        .h_full()
                        .child(sidebar(app, cx, false, true, true))
                        .with_animation(("ov-sb", ov), fx::anim(fx::MOVE_MS), |d, t| d.left(px(lerp(-sidebar_outer_w(false), 0.0, t)))),
                ),
            )
        })
        .child(toasts(app, cx))
        .map(|d| match app.dialog {
            Some(Dialog::Review) => d.child(review_dialog(app, cx).with_animation(("dlg", dlg), fx::anim(fx::MOVE_MS), dialog_in)),
            Some(Dialog::CustomReview) => d.child(custom_review_dialog(app, cx).with_animation(("dlg", dlg), fx::anim(fx::MOVE_MS), dialog_in)),
            Some(Dialog::Calibrate) => d.child(calibrate_dialog(app, cx).with_animation(("dlg", dlg), fx::anim(fx::MOVE_MS), dialog_in)),
            Some(Dialog::FlashFirmware) => d.child(flash_firmware_dialog(app, cx).with_animation(("dlg", dlg), fx::anim(fx::MOVE_MS), dialog_in)),
            None => d,
        })
        .children(light_dropdown_overlay(app, cx, vw, vh))
        .children(crate::libhmk_ui::preset_dropdown_overlay(app, cx, vw, vh))
        .children(crate::libhmk_ui::profile_dropdown_overlay(app, cx, vw, vh))
        .children(compact_tooltip_overlay(app, compact && !overlay, vw, vh))
        .children(help_popover(app, vw, vh))
        .children(drag_ghost_overlay(app))
}

fn compact_tooltip_overlay(app: &Leiifa, show: bool, vw: f32, vh: f32) -> Option<AnyElement> {
    if !show {
        return None;
    }
    let label = app.compact_tooltip?;
    let b = app.compact_nav_bounds.borrow().get(label).copied()?;
    let left = (f32::from(b.origin.x) + f32::from(b.size.width) + 12.0).min((vw - 180.0).max(8.0));
    let top = (f32::from(b.origin.y) + (f32::from(b.size.height) - 30.0) * 0.5).clamp(8.0, (vh - 38.0).max(8.0));
    Some(
        div()
            .id("compact-tt")
            .absolute()
            .left(px(left))
            .top(px(top))
            .h(px(30.))
            .px_3()
            .rounded_md()
            .bg(rgb(PANEL_HI))
            .border_1()
            .border_color(rgb(LINE))
            .shadow_lg()
            .flex()
            .items_center()
            .text_size(px(12.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(rgb(TEXT))
            .whitespace_nowrap()
            .child(label)
            .into_any_element(),
    )
}

fn drag_ghost_overlay(app: &Leiifa) -> Option<AnyElement> {
    if !app.libhmk_drag_active {
        return None;
    }
    let payload = app.libhmk_drag_payload?;
    let pos = app.libhmk_drag_pos?;
    let label = match payload {
        LibhmkDragPayload::Keycode(code) => madctl::libhmk::kc_name(code),
        LibhmkDragPayload::Gamepad(btn) => madctl::libhmk::gamepad_btn_name(btn),
    };
    Some(
        div()
            .absolute()
            .left(px(f32::from(pos.x) + 14.0))
            .top(px(f32::from(pos.y) + 14.0))
            .px_3()
            .py(px(6.))
            .rounded_md()
            .bg(rgb(accent()))
            .text_color(rgb(on_accent()))
            .text_size(px(12.5))
            .font_weight(FontWeight::BOLD)
            .shadow_lg()
            .child(label)
            .into_any_element(),
    )
}

/// Dialogs fade in while the box rises a few pixels into place.
fn dialog_in(d: Stateful<Div>, t: f32) -> Stateful<Div> {
    d.opacity(t).pt(px(lerp(24.0, 0.0, t)))
}

/// Flush sidebar width in compact (icon-only) vs full mode.
pub fn sidebar_outer_w(compact: bool) -> f32 {
    if compact { 64.0 } else { 232.0 }
}

// ---------------------------------------------------------------- "?" popovers

/// Which help topic a page's title "?" opens.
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

/// A "?" icon. Hover shows its explanation; click pins it open (click
/// outside or Esc closes it). `slot` tells two "?" with the same topic apart.
pub fn help(app: &Leiifa, cx: &mut Cx, topic: Topic, slot: u8) -> Stateful<Div> {
    let key = (topic, slot);
    let store = app.help_bounds.clone();
    let open = app.help_pinned == Some(key) || app.help_hover == Some(key);
    let pinned = app.help_pinned == Some(key);
    div()
        .id(("help", topic.n() * 4 + slot as usize))
        .relative()
        .flex_none()
        .size(px(17.))
        .rounded_full()
        .bg(rgb(if pinned { accent() } else if open { PANEL_HI } else { FIELD }))
        .border_1()
        .border_color(rgb(if open { accent() } else { LINE }))
        .text_color(rgb(if pinned { on_accent() } else if open { accent() } else { MUTED }))
        .text_size(px(10.5))
        .font_weight(FontWeight::SEMIBOLD)
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .child("?")
        .child(
            canvas(
                move |b, _, _| {
                    store.borrow_mut().insert(key, b);
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full(),
        )
        .on_hover(cx.listener(move |this, on: &bool, _, cx| {
            if *on {
                if this.help_hover != Some(key) && this.help_pinned != Some(key) {
                    this.help_anim += 1;
                }
                this.help_hover = Some(key);
            } else if this.help_hover == Some(key) {
                this.help_hover = None;
            }
            cx.notify();
        }))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.help_pinned = if this.help_pinned == Some(key) { None } else { Some(key) };
                cx.notify();
            }),
        )
}

/// The open popover, next to its "?": below and to the right, flipped to the
/// left near the right edge and above near the bottom, never outside the window.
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
    if left + W > vw - M {
        left = bx + bw - W + 12.0; // flip to the left
    }
    let left = left.clamp(M, (vw - W - M).max(M));
    let below = by + bh + 8.0;
    let top = if below + est > vh - M { (by - 8.0 - est).max(M) } else { below };
    let measure = app.help_h.clone();
    let panel = div()
        .id("help-pop")
        .absolute()
        .left(px(left))
        .top(px(top))
        .w(px(W))
        .flex()
        .flex_col()
        .gap(px(10.))
        .p_4()
        .rounded_xl()
        .bg(rgb(PANEL_HI))
        .border_1()
        .border_color(rgb(LINE))
        .shadow(vec![
            BoxShadow {
                color: rgba(0x0000007a).into(),
                offset: point(px(0.), px(10.)),
                blur_radius: px(28.),
                spread_radius: px(-4.),
            },
            BoxShadow {
                color: rgba(0x00000040).into(),
                offset: point(px(0.), px(2.)),
                blur_radius: px(6.),
                spread_radius: px(0.),
            },
        ])
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            canvas(
                move |b, _, _| {
                    measure.set(f32::from(b.size.height));
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full(),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(icon(glyph::INFO).size(px(14.)).text_color(rgb(accent())))
                .child(div().flex_1().min_w_0().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(TEXT)).child(h.title))
                .when(pinned, |d| d.child(chip("Esc"))),
        )
        .child(div().w_full().h(px(1.)).bg(rgb(LINE_SUBTLE)))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .children(h.text.iter().map(|t| div().text_size(px(12.5)).line_height(px(19.)).text_color(rgb(BODY)).child(*t))),
        );
    Some(panel.with_animation(("help-pop", app.help_anim), fx::anim(120), |d, t| d.opacity(t)).into_any_element())
}

/// Like the reference: a friendly picture and what to do, instead of a cut-off page.
fn too_small(app: &Leiifa) -> impl IntoElement {
    div().flex().flex_col().flex_1().items_center().justify_center().gap_4().p_6().child(
        div()
            .flex()
            .flex_col()
            .items_center()
            .w(px(150.))
            .rounded_lg()
            .border_2()
            .border_color(rgb(MUTED))
            .child(
                div()
                    .flex()
                    .gap(px(4.))
                    .w_full()
                    .px_2()
                    .py(px(6.))
                    .border_b_2()
                    .border_color(rgb(MUTED))
                    .children((0..3).map(|_| div().size(px(7.)).rounded_full().border_1().border_color(rgb(MUTED)))),
            )
            .child(div().py_3().child(app.art.picture(madctl::features::performance::MODEL_SWITCH_TYPE, 90.0, 0.0))),
    )
    .child(div().text_size(px(22.)).font_weight(FontWeight::BOLD).child(format!("Your window is too small for {APP_NAME}")))
    .child(body_text("Please make the window bigger, or move it to a larger screen.", true))
}

// ---------------------------------------------------------------- rail + sidebar

fn rail(app: &Leiifa, cx: &mut Cx) -> impl IntoElement {
    let items = [(glyph::KEYBOARD, "Keys", Page::Quick), (glyph::SETTINGS, "Setup", Page::General), (glyph::HELP, "Help", Page::Help)];
    let now = app.page.rail();
    div()
        .flex()
        .flex_col()
        .flex_none()
        .items_center()
        .gap_1()
        .w(px(RAIL_W))
        .h_full()
        .pt_3()
        .pb_3()
        .bg(rgb(RAIL))
        .border_r_1()
        .border_color(rgb(LINE_SUBTLE))
        .child(
            // Custom geometric Leiifa60 HE emblem badge
            div()
                .size(px(34.))
                .mb_4()
                .rounded_lg()
                .bg(rgb(PANEL))
                .border_1()
                .border_color(rgb(LINE))
                .flex()
                .items_center()
                .justify_center()
                .child(icon(glyph::LEIIFA_MARK).size(px(22.)).text_color(rgb(accent()))),
        )
        .children(items.into_iter().enumerate().map(|(i, (g, name, target))| {
            let active = now == i;
            let focused = app.focus_area == Some(FocusArea::Rail(i));
            let el = div()
                .id(("rail", i))
                .w(px(44.))
                .py(px(7.))
                .rounded_md()
                .border_1()
                .border_color(if active { rgb(LINE).into() } else { gpui::transparent_black() })
                .flex()
                .flex_col()
                .items_center()
                .gap(px(3.))
                .text_size(px(10.))
                .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                .whitespace_nowrap()
                .cursor_pointer()
                .text_color(rgb(if active { TEXT } else { MUTED }))
                .child(icon(g).size(px(18.)).text_color(rgb(if active { accent() } else { MUTED })))
                .child(name)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.page.rail() != i {
                        this.set_page(target);
                    }
                    cx.notify();
                }))
                .map(|d| if active { d.bg(rgb(PANEL_HI)) } else { fx::hover_bg(d, format!("rail{i}"), None, PANEL_HI, true) });
            with_focus_ring(el, focused)
        }))
}

struct NavItem {
    id: &'static str,
    icon: &'static str,
    label: &'static str,
    page: Page,
}

const NAV_KEYBOARD: &[NavItem] = &[
    NavItem { id: "s-quick", icon: glyph::QUICK, label: "Quick Settings", page: Page::Quick },
    NavItem { id: "s-act", icon: glyph::ACTUATION, label: "Actuation Point", page: Page::Actuation },
    NavItem { id: "s-rt", icon: glyph::RAPID, label: "Rapid Trigger", page: Page::Rapid },
    NavItem { id: "s-rgb", icon: glyph::LIGHT, label: "Lighting", page: Page::Lighting },
    NavItem { id: "s-map", icon: glyph::REMAP, label: "Remap", page: Page::Remap },
    NavItem { id: "s-adv", icon: glyph::ADVANCED, label: "Advanced Keys", page: Page::Advanced },
];

const NAV_SETTINGS: &[NavItem] = &[
    NavItem { id: "s-gen", icon: glyph::GENERAL, label: "General Settings", page: Page::General },
    NavItem { id: "s-sw", icon: glyph::SWITCH, label: "Switch Selector", page: Page::Switch },
    NavItem { id: "s-bak", icon: glyph::BACKUP, label: "Backups", page: Page::Backups },
];

const NAV_HELP: &[NavItem] = &[NavItem { id: "s-about", icon: glyph::INFO, label: "About", page: Page::Help }];

/// Row of a page in its sidebar menu.
pub fn nav_index(p: Page) -> usize {
    nav_items(p.rail()).2.iter().position(|it| it.page == p).unwrap_or(0)
}

fn nav_items(rail: usize) -> (&'static str, &'static str, &'static [NavItem]) {
    match rail {
        0 => ("Keyboard Configuration", "Pages", NAV_KEYBOARD),
        1 => ("Settings", "Keyboard settings", NAV_SETTINGS),
        _ => ("Help", "Help", NAV_HELP),
    }
}

/// The sidebar. `compact` = icons only (the reference's collapsed look);
/// `forced` = the window is too narrow for the full one, so expanding opens
/// it on top of the page instead of pushing the keyboard aside.
pub fn sidebar(app: &Leiifa, cx: &mut Cx, compact: bool, forced: bool, overlay: bool) -> Stateful<Div> {
    let now = app.page;
    let (title, heading, items) = nav_items(now.rail());
    let c = &app.conn;
    let (dot, pill_bg, pill_border, sub) = if c.usb_mode == UsbMode::CustomLibhmk {
        match hmk_rate_label(app) {
            Some(rate) => (OK, OK_BG, OK_BORDER, format!("● Custom · {rate}")),
            None if app.libhmk_fetch_failed => (WARN, WARN_BG, WARN_BORDER, "● Custom · Read failed".to_string()),
            None => (OK, OK_BG, OK_BORDER, "● Custom · Reading…".to_string()),
        }
    } else if c.usb_mode == UsbMode::DuckBreadIap {
        (WARN, WARN_BG, WARN_BORDER, "● Bootloader mode".to_string())
    } else if !c.connected {
        (BAD, BAD_BG, BAD_BORDER, "● Disconnected".to_string())
    } else if c.unverified() {
        (WARN, WARN_BG, WARN_BORDER, format!("● HE {} · read-only", c.he_version))
    } else {
        (OK, OK_BG, OK_BORDER, format!("● HE {}", c.he_version))
    };
    let toggle_btn = div()
        .id(if overlay { "sb-toggle-ov" } else { "sb-toggle" })
        .size(px(28.))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded_md()
        .cursor_pointer()
        .child(icon(if compact { glyph::EXPAND } else { glyph::COLLAPSE }).size(px(18.)).text_color(rgb(MUTED)))
        .on_click(cx.listener(move |this, _, _, cx| {
            if compact {
                if forced {
                    this.sidebar_overlay = true;
                    this.ov_anim += 1;
                } else {
                    this.sb_from = sidebar_outer_w(true);
                    this.sb_anim += 1;
                    this.sidebar_open = true;
                }
                this.compact_tooltip = None;
            } else if overlay {
                this.sidebar_overlay = false;
            } else {
                this.sb_from = sidebar_outer_w(false);
                this.sb_anim += 1;
                this.sidebar_open = false;
            }
            cx.notify();
        }));
    let toggle_btn = fx::hover_bg(toggle_btn, if overlay { "sb-toggle-ov" } else { "sb-toggle" }, None, PANEL_HI, true);
    const ROW_H: f32 = 36.0;
    let gap = if compact { 4.0 } else { 2.0 };
    let active_idx = items.iter().position(|it| it.page == now);
    let row_els: Vec<AnyElement> = items
        .iter()
        .enumerate()
        .map(|(idx, it)| {
            let active = it.page == now;
            let page = it.page;
            let dirty = app.page_is_dirty(page);
            let focused = !overlay && app.focus_area == Some(FocusArea::Sidebar(idx));
            let row_key = format!("{}{}", it.id, if overlay { "-ov" } else { "" });
            let tt_label = it.label;
            let tt_bounds = app.compact_nav_bounds.clone();
            let row = div()
                .id(SharedString::from(row_key.clone()))
                .relative()
                .flex()
                .items_center()
                .h(px(ROW_H))
                .rounded_md()
                .cursor_pointer()
                .map(|d| {
                    if compact {
                        d.justify_center().w(px(40.))
                    } else {
                        d.gap(px(10.))
                            .px(px(10.))
                            .text_size(px(13.5))
                            .text_color(rgb(if active { TEXT } else { BODY }))
                            .when(active, |d| d.font_weight(FontWeight::SEMIBOLD))
                    }
                })
                .child(icon(it.icon).size(px(if compact { 18. } else { 17. })).text_color(rgb(if active { accent() } else { MUTED })))
                .when(!compact, |d| {
                    d.child(div().flex_1().min_w_0().whitespace_nowrap().overflow_hidden().child(it.label))
                        .when(dirty, |d| d.child(div().size(px(6.)).flex_none().rounded_full().bg(rgb(accent()))))
                })
                .when(compact && dirty, |d| {
                    d.child(div().absolute().top(px(5.)).right(px(5.)).size(px(6.)).rounded_full().bg(rgb(accent())))
                })
                .when(compact && !overlay, |d| {
                    d.child(
                        canvas(
                            move |b, _, _| {
                                tt_bounds.borrow_mut().insert(tt_label, b);
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .size_full(),
                    )
                    .on_hover(cx.listener(move |this, on: &bool, _, cx| {
                        if *on {
                            this.compact_tooltip = Some(tt_label);
                        } else if this.compact_tooltip == Some(tt_label) {
                            this.compact_tooltip = None;
                        }
                        cx.notify();
                    }))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_page(page);
                    this.sidebar_overlay = false;
                    this.compact_tooltip = None;
                    cx.notify();
                }));
            // the active row's highlight is drawn underneath (it slides); others fade on hover
            let row = fx::hover_bg(row, row_key, None, PANEL_HI, !active);
            with_focus_ring(row, focused).into_any_element()
        })
        .collect();
    let highlight: Option<AnyElement> = active_idx.map(|to| {
        let to_y = to as f32 * (ROW_H + gap);
        let hl = div()
            .absolute()
            .left_0()
            .right_0()
            .h(px(ROW_H))
            .rounded_md()
            .bg(rgb(PANEL_HI))
            .border_1()
            .border_color(rgb(LINE));
        match app.nav_from {
            Some(from) if from != to => {
                let from_y = from as f32 * (ROW_H + gap);
                hl.with_animation((if overlay { "nav-hl-ov" } else { "nav-hl" }, app.nav_anim), fx::anim(fx::MOVE_MS), move |d, t| {
                    d.top(px(lerp(from_y, to_y, t)))
                })
                .into_any_element()
            }
            _ => hl.top(px(to_y)).into_any_element(),
        }
    });
    let rows = div().relative().flex().flex_col().gap(px(gap)).when(!compact, |d| d.w_full()).children(highlight).children(row_els);
    let base = div()
        .id(if overlay { "sidebar-ov" } else { "sidebar" })
        .flex()
        .flex_col()
        .flex_none()
        .h_full()
        .bg(rgb(SURFACE_CHROME))
        .border_r_1()
        .border_color(rgb(if overlay { LINE } else { LINE_SUBTLE }));
    if compact {
        return base
            .w(px(64.))
            .items_center()
            .py_3()
            .gap_1()
            .child(toggle_btn)
            .child(
                div()
                    .relative()
                    .mt_2()
                    .mb_2()
                    .p(px(6.))
                    .rounded_lg()
                    .bg(rgb(PANEL))
                    .border_1()
                    .border_color(rgb(LINE))
                    .child(mini_keyboard(app.white))
                    .child(div().absolute().top(px(3.)).right(px(3.)).size(px(6.)).rounded_full().bg(rgb(dot))),
            )
            .child(rows)
            .child(div().flex_1())
            .child(div().font_family(MONO_FONT).text_size(px(10.5)).text_color(rgb(FAINT)).child(format!("v{APP_VERSION}")));
    }
    base.w(px(232.))
        .px_3()
        .py_3()
        .when(overlay, |d| d.shadow_lg())
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .pl_1()
                .pb_3()
                .child(div().text_size(px(13.5)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(TEXT)).child(title))
                .child(toggle_btn),
        )
        // Machined inset hardware module card
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .p_3()
                .rounded_lg()
                .bg(rgb(PANEL))
                .border_1()
                .border_color(rgb(LINE))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(mini_keyboard(app.white))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_size(px(13.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(TEXT))
                                        .whitespace_nowrap()
                                        .child("MAD60 HE V2"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(rgb(MUTED))
                                        .whitespace_nowrap()
                                        .child("60% Hall Effect"),
                                ),
                        ),
                )
                .child(div().flex().child(status_pill(sub, dot, pill_bg, pill_border))),
        )
        .child(
            div()
                .px_2()
                .pt_4()
                .pb(px(6.))
                .text_size(px(10.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(MUTED))
                .child(heading.to_ascii_uppercase()),
        )
        .child(rows)
        .child(div().flex_1())
        .child(
            div()
                .pt_3()
                .border_t_1()
                .border_color(rgb(LINE_SUBTLE))
                .flex()
                .justify_center()
                .font_family(MONO_FONT)
                .text_size(px(11.))
                .text_color(rgb(FAINT))
                .child(format!("{APP_NAME} v{APP_VERSION}")),
        )
}

/// Tiny keyboard drawing for the device card.
fn mini_keyboard(white: bool) -> Div {
    let (case, key) = if white { (0xe9e9ec, 0xc4c5cb) } else { (0x2a2b2f, 0x45464c) };
    let mut rows = div().flex().flex_col().gap(px(1.)).p(px(3.)).rounded_sm().bg(rgb(case));
    for _ in 0..4 {
        rows = rows.child(div().flex().gap(px(1.)).children((0..10).map(|_| div().w(px(4.)).h(px(3.)).bg(rgb(key)))));
    }
    rows
}

// ---------------------------------------------------------------- top bar

fn top_bar(app: &Leiifa, cx: &mut Cx) -> impl IntoElement {
    let c = &app.conn;
    let is_libhmk = c.usb_mode == UsbMode::CustomLibhmk;
    let primary_focused = app.focus_area == Some(FocusArea::PrimaryAction);
    let prof_idx = app.libhmk.as_ref().map(|s| s.profile as usize).unwrap_or(0).min(3);
    let prof_color_hex = crate::libhmk_ui::profile_glow_color(prof_idx);
    let fw_note = app.fw_progress_text().or_else(|| {
        if !is_libhmk && app.busy() {
            Some("Talking to the keyboard…".to_string())
        } else {
            None
        }
    });

    let left_half: Div = if is_libhmk {
        let prof_icon = app.profile_icon(prof_idx);
        let icon_badge = div()
            .id("top-prof-icon")
            .size(px(28.))
            .flex_none()
            .rounded_full()
            .border_2()
            .border_color(rgb(prof_color_hex))
            .bg(rgb(FIELD))
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_center()
            .child(icon(prof_icon).size(px(14.)).text_color(rgb(TEXT)))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.profile_icon_picker_open = !this.profile_icon_picker_open;
                cx.notify();
            }));

        let editing_this_prof = app.profile_editing.as_ref().is_some_and(|(idx, _)| *idx == prof_idx);
        let title_row: AnyElement = if editing_this_prof {
            let draft_txt = app
                .profile_editing
                .as_ref()
                .map(|(_, t)| format!("{t}|"))
                .unwrap_or_default();
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .id("top-prof-input")
                        .w(px(164.))
                        .h(px(28.))
                        .px_2()
                        .rounded_md()
                        .bg(rgb(FIELD))
                        .border_1()
                        .border_color(rgb(accent()))
                        .flex()
                        .items_center()
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(TEXT))
                        .child(draft_txt)
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
                )
                .child(
                    div()
                        .id("top-prof-ok")
                        .px_2()
                        .py(px(3.))
                        .rounded_sm()
                        .bg(rgb(accent()))
                        .text_size(px(11.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(on_accent()))
                        .cursor_pointer()
                        .child("Save")
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.commit_profile_rename();
                            cx.notify();
                        })),
                )
                .into_any_element()
        } else {
            let open = app.profile_menu_open;
            let locked = app.busy() || app.calibrating();
            let store = app.profile_menu_bounds.clone();
            div()
                .id("top-prof-dd")
                .relative()
                .flex()
                .items_center()
                .gap_2()
                .h(px(32.))
                .px(px(10.))
                .rounded_md()
                .bg(rgb(if open { PANEL_HI } else { FIELD }))
                .border_1()
                .border_color(rgb(if open { accent() } else { LINE }))
                .when(!locked, |d| {
                    d.cursor_pointer().hover(|s| s.border_color(rgb(if open { accent() } else { MUTED })).bg(rgb(PANEL_HI)))
                })
                .when(locked, |d| d.opacity(0.6))
                .child(
                    div()
                        .text_size(px(13.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(TEXT))
                        .whitespace_nowrap()
                        .child(app.profile_name(prof_idx).to_string()),
                )
                .child(chip(&format!("P{}", prof_idx + 1)).font_family(MONO_FONT))
                .child(
                    icon(if open { glyph::CHEV_UP } else { glyph::CHEV_DOWN })
                        .size(px(15.))
                        .text_color(rgb(if open { TEXT } else { MUTED })),
                )
                .child(
                    canvas(
                        move |b, _, _| {
                            *store.borrow_mut() = Some(b);
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .size_full(),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        if !this.busy() && !this.calibrating() {
                            this.profile_menu_open = !this.profile_menu_open;
                            this.profile_icon_picker_open = false;
                            this.libhmk_confirm_action = None;
                            cx.notify();
                        }
                    }),
                )
                .into_any_element()
        };

        let inline_icon_bar = app.profile_icon_picker_open.then(|| {
            let cur_ic = app.profile_meta[prof_idx].icon_idx % PROFILE_ICONS.len();
            div()
                .flex()
                .items_center()
                .gap_1()
                .px_2()
                .py(px(3.))
                .rounded_md()
                .bg(rgb(FIELD))
                .border_1()
                .border_color(rgb(LINE))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .children(PROFILE_ICONS.iter().enumerate().map(|(i, &(_lbl, g))| {
                    let on = cur_ic == i;
                    div()
                        .id(("top-ic-pick", i))
                        .size(px(24.))
                        .rounded_sm()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .bg(rgb(if on { accent() } else { PANEL }))
                        .child(icon(g).size(px(13.)).text_color(rgb(if on { on_accent() } else { BODY })))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.set_profile_icon(prof_idx, i);
                            this.profile_icon_picker_open = false;
                            cx.notify();
                        }))
                }))
        });

        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .flex_1()
            .min_w_0()
            .child(icon_badge)
            .child(title_row)
            .children(inline_icon_bar)
            .child(div().text_size(px(13.)).text_color(rgb(FAINT)).child("/"))
            .child(
                div()
                    .text_size(px(13.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(MUTED))
                    .whitespace_nowrap()
                    .child(app.page.title()),
            )
            .when_some(fw_note, |d, msg| {
                d.child(status_pill(msg, WARN, WARN_BG, WARN_BORDER))
            })
    } else {
        div()
            .flex()
            .items_center()
            .gap_3()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .text_size(px(14.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(TEXT))
                    .whitespace_nowrap()
                    .child(app.page.title()),
            )
            .when_some(fw_note, |d, msg| {
                d.child(status_pill(msg, WARN, WARN_BG, WARN_BORDER))
            })
    };

    let icon_btn = |id: &'static str, g: &'static str, enabled: bool| {
        div()
            .id(id)
            .size(px(30.))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded_md()
            .border_1()
            .border_color(gpui::transparent_black())
            .when(enabled, |d| {
                d.cursor_pointer()
                    .hover(|s| s.bg(rgb(PANEL_HI)).border_color(rgb(LINE)))
            })
            .child(icon(g).size(px(16.)).text_color(rgb(if enabled { TEXT } else { FAINT })))
    };

    let right_half: Div = if is_libhmk {
        let hmk_n = app.libhmk_change_count();
        let hmk_dirty = hmk_n > 0;
        let locked = app.busy() || app.calibrating();
        let hmk_undo = app.libhmk_can_undo() && !locked;
        let hmk_redo = app.libhmk_can_redo() && !locked;
        let hmk_saving = app.libhmk_saving();
        let can_save = hmk_dirty && !locked;
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_end()
            .gap_2()
            .when(hmk_dirty, |d| {
                d.child(
                    div()
                        .id("hmk-changes")
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .px(px(9.))
                        .py(px(4.))
                        .rounded_full()
                        .bg(rgb(WARN_BG))
                        .border_1()
                        .border_color(rgb(WARN_BORDER))
                        .cursor_pointer()
                        .hover(|s| s.border_color(rgb(WARN)))
                        .text_size(px(11.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(WARN))
                        .child(div().size(px(6.)).rounded_full().bg(rgb(WARN)))
                        .child(format!("{hmk_n} unsaved {}", if hmk_n == 1 { "change" } else { "changes" }))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open_dialog(Dialog::CustomReview);
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("hmk-revert")
                        .px_2()
                        .py(px(5.))
                        .rounded_md()
                        .when(!locked, |d| d.cursor_pointer().hover(|s| s.text_color(rgb(TEXT)).bg(rgb(PANEL_HI))))
                        .text_size(px(12.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(if locked { FAINT } else { MUTED }))
                        .child("Revert")
                        .on_click(cx.listener(|this, _, _, cx| {
                            if !this.busy() && !this.calibrating() {
                                this.libhmk_revert();
                                cx.notify();
                            }
                        })),
                )
                .child(div().w(px(1.)).h(px(18.)).mx(px(2.)).bg(rgb(LINE)))
            })
            .child(
                icon_btn("hmk-undo", glyph::UNDO, hmk_undo).on_click(cx.listener(|this, _, _, cx| {
                    if this.libhmk_can_undo() && !this.busy() && !this.calibrating() {
                        this.libhmk_undo();
                        cx.notify();
                    }
                })),
            )
            .child(
                icon_btn("hmk-redo", glyph::REDO, hmk_redo).on_click(cx.listener(|this, _, _, cx| {
                    if this.libhmk_can_redo() && !this.busy() && !this.calibrating() {
                        this.libhmk_redo();
                        cx.notify();
                    }
                })),
            )
            .child(div().w(px(1.)).h(px(18.)).mx(px(2.)).bg(rgb(LINE)))
            .child(with_focus_ring(
                primary("hmk-save", if hmk_saving { "Saving…" } else { "Save" }, can_save).on_click(cx.listener(|this, _, _, cx| {
                    this.libhmk_save(cx);
                })),
                primary_focused,
            ))
    } else {
        let dirty = app.drafts.is_dirty();
        let n = if dirty { app.drafts.changes().len() } else { 0 };
        let undo_on = app.drafts.can_undo();
        let redo_on = app.drafts.can_redo();
        let applying = app.busy() && dirty && !app.calibrating();
        let can_apply = dirty && !app.busy() && !app.calibrating();
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_end()
            .gap_2()
            .when(dirty, |d| {
                d.child(
                    div()
                        .id("changes")
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .px(px(9.))
                        .py(px(4.))
                        .rounded_full()
                        .bg(rgb(WARN_BG))
                        .border_1()
                        .border_color(rgb(WARN_BORDER))
                        .cursor_pointer()
                        .hover(|s| s.border_color(rgb(WARN)))
                        .text_size(px(11.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(WARN))
                        .child(div().size(px(6.)).rounded_full().bg(rgb(WARN)))
                        .child(format!("{n} unsaved {}", if n == 1 { "change" } else { "changes" }))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open_dialog(Dialog::Review);
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("revert")
                        .px_2()
                        .py(px(5.))
                        .rounded_md()
                        .cursor_pointer()
                        .text_size(px(12.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(MUTED))
                        .hover(|s| s.text_color(rgb(TEXT)).bg(rgb(PANEL_HI)))
                        .child("Revert")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.revert();
                            cx.notify();
                        })),
                )
                .child(div().w(px(1.)).h(px(18.)).mx(px(2.)).bg(rgb(LINE)))
            })
            .child(
                icon_btn("undo", glyph::UNDO, undo_on).on_click(cx.listener(|this, _, _, cx| {
                    this.undo();
                    cx.notify();
                })),
            )
            .child(
                icon_btn("redo", glyph::REDO, redo_on).on_click(cx.listener(|this, _, _, cx| {
                    this.redo();
                    cx.notify();
                })),
            )
            .child(div().w(px(1.)).h(px(18.)).mx(px(2.)).bg(rgb(LINE)))
            .child(with_focus_ring(
                primary("apply", if applying { "Writing…" } else { "Apply changes" }, can_apply).on_click(cx.listener(|this, _, _, cx| {
                    if this.drafts.is_dirty() && !this.busy() && !this.calibrating() {
                        this.open_dialog(Dialog::Review);
                        cx.notify();
                    }
                })),
                primary_focused,
            ))
    };

    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .w_full()
        .h(px(52.))
        .px_5()
        .bg(rgb(PANEL_TOP))
        .border_b_1()
        .border_color(rgb(LINE_SUBTLE))
        .child(left_half)
        .child(right_half)
}

fn look_switch(app: &Leiifa, prefix: &'static str, cx: &mut Cx) -> impl IntoElement {
    div()
        .flex()
        .flex_none()
        .p(px(3.))
        .rounded_md()
        .bg(rgb(FIELD))
        .border_1()
        .border_color(rgb(LINE_SUBTLE))
        .children([("white", "White", true), ("black", "Black", false)].map(|(suffix, label, white)| {
            let on = app.white == white;
            let key = format!("{prefix}-look-{suffix}");
            div()
                .id(SharedString::from(key.clone()))
                .px_3()
                .py(px(5.))
                .rounded_sm()
                .text_size(px(13.))
                .cursor_pointer()
                .when(on, |d| d.bg(rgb(accent())).text_color(rgb(on_accent())).font_weight(FontWeight::SEMIBOLD))
                .when(!on, |d| d.text_color(rgb(MUTED)).hover(|s| s.text_color(rgb(TEXT))))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.white = white;
                    cx.notify();
                }))
                .map(|d| if on { d } else { fx::hover_bg(d, key, None, PANEL_HI, true) })
        }))
}

// ---------------------------------------------------------------- banners

fn banner(id: &'static str, bg: u32, border: u32, fg: u32, text: String) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap_3()
        .w_full()
        .px_4()
        .py(px(10.))
        .rounded_lg()
        .bg(rgb(bg))
        .border_1()
        .border_color(rgb(border))
        .text_size(px(13.))
        .text_color(rgb(TEXT))
        .child(icon(glyph::WARNING).size(px(18.)).text_color(rgb(fg)))
        .child(div().flex_1().min_w_0().child(text))
}

fn banners(app: &Leiifa, cx: &mut Cx) -> Vec<AnyElement> {
    let mut out = Vec::new();
    let c = &app.conn;
    if let Some(cal) = &app.calib {
        let left = cal.progress.targets.len() - cal.progress.done();
        let text = if left == 0 {
            "Calibration is running. Every key you picked was pressed fully: press Finish and save.".to_string()
        } else {
            format!("Calibration is running: press the {left} highlighted {} all the way down, then Finish and save.", if left == 1 { "key" } else { "keys" })
        };
        let b = banner("b-cal", WARN_BG, WARN_BORDER, WARN, text);
        out.push(if app.page == Page::Switch {
            b.into_any_element()
        } else {
            b.child(button("go-switch", "Go to Switch Selector", true).on_click(cx.listener(|this, _, _, cx| {
                this.set_page(Page::Switch);
                cx.notify();
            })))
            .into_any_element()
        });
    }
    if let Some((targets, pressed)) = &app.libhmk_cal {
        let left = targets.len().saturating_sub(pressed.len());
        let text = if left == 0 {
            "Calibration is running. Every highlighted key has been pressed: click Finish & Save.".to_string()
        } else {
            format!(
                "Calibration is running: press the {left} highlighted {} all the way down, then click Finish & Save.",
                if left == 1 { "key" } else { "keys" }
            )
        };
        let b = banner("b-hmk-cal", WARN_BG, WARN_BORDER, WARN, text);
        out.push(if app.page == Page::Switch {
            b.into_any_element()
        } else {
            b.child(button("go-hmk-switch", "Go to Switch Selector", true).on_click(cx.listener(|this, _, _, cx| {
                this.set_page(Page::Switch);
                cx.notify();
            })))
            .into_any_element()
        });
    }
    if c.usb_mode == UsbMode::CustomLibhmk {
        // Custom libhmk supports all pages including Backups cleanly.
    } else if c.usb_mode == UsbMode::DuckBreadIap {
        out.push(
            banner(
                "b-iap",
                WARN_BG,
                WARN_BORDER,
                WARN,
                "Keyboard is in Bootloader mode. Open General Settings to flash Stock HE 1.01 or Custom libhmk safely.".into(),
            )
            .child(button("go-iap-fw", "Firmware Switcher", true).on_click(cx.listener(|this, _, _, cx| {
                this.set_page(Page::General);
                cx.notify();
            })))
            .into_any_element(),
        );
    } else if !c.connected {
        let mut text = "Keyboard not connected. Plug it in (and close the web driver tab); this window finds it by itself.".to_string();
        if app.drafts.is_dirty() {
            text.push_str(" Your unsaved changes are kept.");
        }
        out.push(
            banner("b-conn", BAD_BG, BAD_BORDER, BAD, text)
                .child(button("reconnect", "Try again", true).on_click(cx.listener(|this, _, _, cx| this.reconnect(cx))))
                .into_any_element(),
        );
    } else if c.unverified() && !c.override_unverified {
        out.push(
            banner(
                "b-fw",
                WARN_BG,
                WARN_BORDER,
                WARN,
                format!(
                    "Firmware {} hasn't been checked with this app, so nothing will be written to the keyboard. Reading works.",
                    c.he_version
                ),
            )
            .child(button("go-general", "Settings", true).on_click(cx.listener(|this, _, _, cx| {
                this.set_page(Page::General);
                cx.notify();
            })))
            .into_any_element(),
        );
    }
    if c.usb_mode == UsbMode::StockHe101 && app.page == Page::Lighting && app.light_locked {
        out.push(
            banner(
                "b-light-lock",
                WARN_BG,
                WARN_BORDER,
                WARN,
                "Lighting is currently locked by the keyboard, so lighting controls are disabled.".into(),
            )
            .into_any_element(),
        );
    }
    out
}

// ---------------------------------------------------------------- page body

fn page(app: &mut Leiifa, cx: &mut Cx, compact: bool, content_w: f32, height: f32) -> AnyElement {
    let is_libhmk = app.conn.usb_mode == UsbMode::CustomLibhmk;
    let mut col = div().flex().flex_col().items_center().gap_3().w_full();
    // the keyboard stays put (and instant); the title and cards below it fade and slide in
    let mut content = div().relative().flex().flex_col().gap_3().w_full();
    if app.page.has_keyboard() {
        let with_layers = matches!(app.page, Page::Remap | Page::Advanced);
        if with_layers {
            let max_scale = if is_libhmk {
                if compact { 0.72 } else { 0.76 }
            } else if compact {
                0.88
            } else {
                0.96
            };
            let rail_w = if is_libhmk { 130.0 } else { 126.0 };
            let avail_kb = (content_w - rail_w - 24.0).max(540.0);
            let h_cap = ((height - 190.0) * 0.42 / keyboard::CASE_H).clamp(0.54, max_scale);
            let scale = (avail_kb / keyboard::CASE_W).min(h_cap).clamp(0.54, max_scale);
            let rail = if is_libhmk {
                crate::libhmk_ui::layers_rail(app, cx)
            } else {
                crate::remap::layers_rail(app, cx)
            };
            col = col.child(
                div()
                    .flex()
                    .items_start()
                    .justify_center()
                    .gap_4()
                    .w_full()
                    .child(rail)
                    .child(keyboard::render_scaled(app, scale, cx)),
            );
        } else {
            let max_scale = if is_libhmk {
                if compact { 0.75 } else { 0.79 }
            } else {
                1.0
            };
            let avail_kb = (content_w - 16.0).max(600.0);
            let h_cap = ((height - 190.0) * 0.42 / keyboard::CASE_H).clamp(0.54, max_scale);
            let scale = (avail_kb / keyboard::CASE_W).min(h_cap).clamp(0.54, max_scale);
            if app.page == Page::Quick {
                let case_w = keyboard::CASE_W * scale;
                let ear_x = (14.0 * scale).round();
                let chassis_w = case_w - ear_x;
                let align_to_chassis = chassis_w >= 620.0;
                let strip_wrap = if align_to_chassis {
                    div()
                        .flex()
                        .flex_none()
                        .flex_basis(Length::Auto)
                        .ml(px(ear_x))
                        .w(px(chassis_w))
                        .child(quick_telemetry_strip(app))
                } else {
                    div()
                        .flex()
                        .flex_none()
                        .flex_basis(Length::Auto)
                        .w(px(620.0f32.min(content_w)))
                        .child(quick_telemetry_strip(app))
                };
                col = col.child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_none()
                        .flex_basis(Length::Auto)
                        .gap(px(6.))
                        .map(|d| if align_to_chassis { d.items_start().w(px(case_w)) } else { d.items_center().w_full() })
                        .child(keyboard::render_scaled(app, scale, cx))
                        .child(strip_wrap),
                );
            } else {
                col = col.child(keyboard::render_scaled(app, scale, cx));
            }
        }
        content = content.child(studio_selection_bar(
            app,
            cx,
            if is_libhmk {
                app.page != Page::Switch || app.libhmk_cal.is_none()
            } else {
                app.page != Page::Advanced
            },
        ));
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
    let content = content
        .child(body)
        .with_animation(("page", app.page_anim), fx::anim(fx::MOVE_MS), |d, t| d.opacity(t).top(px(lerp(12.0, 0.0, t))));
    col.child(content).into_any_element()
}

fn format_file_size(bytes: u64) -> String {
    if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

fn backups_page(app: &Leiifa, cx: &mut Cx) -> Div {
    let locked = app.busy() || app.calibrating();
    let mode = app.conn.usb_mode;
    let is_custom = mode == UsbMode::CustomLibhmk;
    let is_stock = mode == UsbMode::StockHe101 && app.conn.connected;
    let can_save = !locked && (is_custom || is_stock);

    let save_hint = if is_custom {
        "Saves all 4 profiles (P1–P4), lighting, macros, gamepad, and switch travel types."
    } else if is_stock {
        "Saves your Stock HE 1.01 actuation, Rapid Trigger, lighting, keymap, macros, and advanced keys."
    } else {
        "Connect your keyboard to save a new backup."
    };

    let top_actions = div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_3()
        .w_full()
        .p_4()
        .rounded_xl()
        .bg(rgb(PANEL))
        .border_1()
        .border_color(rgb(LINE))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().text_size(px(15.)).font_weight(FontWeight::BOLD).text_color(rgb(TEXT)).child("Backup Library"))
                        .child(help(app, cx, Topic::Backups, 0)),
                )
                .child(small_text(save_hint)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    button("bak-refresh", "Refresh list", !locked).on_click(cx.listener(|this, _, _, cx| {
                        this.refresh_backups();
                        cx.notify();
                    })),
                )
                .child(
                    primary("bak-save", if app.busy() { "Working…" } else { "Save Backup Now" }, can_save).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.save_backup_now(cx);
                        },
                    )),
                ),
        );

    // Left Card: Saved Backups List
    let mut list_rows = div()
        .id("bak-list")
        .flex()
        .flex_col()
        .gap_2()
        .w_full()
        .max_h(px(460.))
        .overflow_y_scroll()
        .pr_1();

    if app.backups.is_empty() {
        list_rows = list_rows.child(
            div()
                .p_4()
                .rounded_lg()
                .bg(rgb(FIELD))
                .child(body_text("No backups found yet. Click Save Backup Now to create your first backup.", false)),
        );
    } else {
        for (idx, entry) in app.backups.iter().enumerate() {
            let selected = app.backup_selected.as_ref() == Some(&entry.path);
            let path_sel = entry.path.clone();
            let path_del = entry.path.clone();
            let del_key = format!("bak-del-{}", entry.filename);
            let del_armed = app.backup_confirm.as_deref() == Some(del_key.as_str());

            let (kind_lbl, kind_fg, kind_bg, kind_border, summary_txt) = match &entry.kind {
                BackupKind::Custom(b) => ("Custom 4-Profile", OK, OK_BG, OK_BORDER, b.summary()),
                BackupKind::Stock(b) => ("Stock HE 1.01", 0x60a5fa, PANEL_HI, LINE, stock_backup_summary(b)),
                BackupKind::Invalid(err) => ("Unrecognized", BAD, BAD_BG, BAD_BORDER, err.clone()),
            };

            let row = div()
                .id(("bak-row", idx))
                .flex()
                .items_center()
                .gap_3()
                .w_full()
                .p_3()
                .rounded_lg()
                .bg(rgb(if selected { PANEL_HI } else { FIELD }))
                .border_1()
                .border_color(rgb(if selected { accent() } else { LINE_SUBTLE }))
                .cursor_pointer()
                .hover(|s| s.border_color(rgb(if selected { accent() } else { MUTED })))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .text_size(px(13.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(TEXT))
                                        .whitespace_nowrap()
                                        .overflow_hidden()
                                        .child(entry.filename.clone()),
                                )
                                .child(status_pill(kind_lbl, kind_fg, kind_bg, kind_border)),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(rgb(BODY))
                                .child(summary_txt),
                        )
                        .child(small_text(format!("{} · {}", entry.modified_label, format_file_size(entry.size_bytes)))),
                )
                .child(
                    div()
                        .id(("bak-del", idx))
                        .flex_none()
                        .px_2()
                        .py(px(5.))
                        .rounded_md()
                        .bg(rgb(if del_armed { BAD } else { PANEL }))
                        .border_1()
                        .border_color(rgb(if del_armed { BAD } else { LINE }))
                        .text_size(px(11.5))
                        .font_weight(if del_armed { FontWeight::BOLD } else { FontWeight::MEDIUM })
                        .text_color(rgb(if del_armed { 0xffffff } else { MUTED }))
                        .when(!locked, |d| d.cursor_pointer().hover(|s| s.border_color(rgb(BAD)).text_color(rgb(if del_armed { 0xffffff } else { BAD }))))
                        .child(if del_armed { "Confirm?" } else { "Delete" })
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.busy() && !this.calibrating() {
                                if this.backup_confirm.as_deref() == Some(del_key.as_str()) {
                                    this.delete_backup_file(&path_del, cx);
                                } else {
                                    this.backup_confirm = Some(del_key.clone());
                                    cx.notify();
                                }
                            }
                        })),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.backup_selected = Some(path_sel.clone());
                    this.backup_confirm = None;
                    cx.notify();
                }));
            list_rows = list_rows.child(row);
        }
    }

    let left_card = card()
        .flex_1()
        .min_w_0()
        .min_h(px(360.))
        .p_5()
        .gap_3()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(card_title("Saved Backups", false, true))
                .child(chip(&format!("{} {}", app.backups.len(), if app.backups.len() == 1 { "file" } else { "files" }))),
        )
        .child(list_rows);

    // Right Card: Backup Details + 2-Click Safe Restore
    let selected_entry = app
        .backup_selected
        .as_ref()
        .and_then(|sel| app.backups.iter().find(|b| &b.path == sel));

    let mut right_card = card()
        .flex_none()
        .flex_basis(px(420.))
        .w(px(420.))
        .min_h(px(360.))
        .p_5()
        .gap_3()
        .child(card_title("Backup Details", false, true));

    if let Some(entry) = selected_entry {
        let detail_row = |label: &'static str, value: String| spec_row(label, value);

        let restore_key = format!("bak-rst-{}", entry.filename);
        let restore_armed = app.backup_confirm.as_deref() == Some(restore_key.as_str());

        match &entry.kind {
            BackupKind::Custom(b) => {
                let fw_ver = format!("v{}.{:02}", b.firmware_version >> 8, b.firmware_version & 0xFF);
                let rate = if b.options.high_polling_rate_enabled { "8000 Hz" } else { "1000 Hz" };
                let gp_str = if b.options.xinput_enabled { "Enabled" } else { "Off" };
                let sw_str = match &b.switch_types {
                    Some(v) if v.len() == madctl::libhmk::NUM_KEYS => "Included (61 keys)".to_string(),
                    _ => "Not included".to_string(),
                };
                let mut prof_grid = div().flex().flex_col().gap(px(4.)).w_full();
                for (pi, prof) in b.profiles.iter().enumerate() {
                    let rt_n = prof.actuation.iter().filter(|a| a.rt_down > 0).count();
                    let adv_n = prof.advanced_keys.iter().filter(|ak| ak.kind_id() != 0).count();
                    let gp_n = prof.gamepad_buttons.iter().filter(|&&btn| btn != 0).count();
                    let is_act = pi as u8 == b.active_profile;
                    prof_grid = prof_grid.child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .px_3()
                            .py(px(5.))
                            .rounded_md()
                            .bg(rgb(if is_act { PANEL_HI } else { FIELD }))
                            .border_1()
                            .border_color(rgb(if is_act { accent() } else { LINE }))
                            .text_size(px(12.))
                            .child(
                                div()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(if is_act { accent() } else { TEXT }))
                                    .child(if is_act { format!("P{} (Active)", pi + 1) } else { format!("P{}", pi + 1) }),
                            )
                            .child(div().text_color(rgb(BODY)).child(format!("{rt_n} RT · {adv_n} Adv · {gp_n} Gamepad"))),
                    );
                }

                let can_restore = !locked && is_custom;
                let mismatch_hint = if !is_custom {
                    if mode == UsbMode::StockHe101 {
                        Some("This backup is for Custom firmware. Switch to Custom firmware in General Settings to restore it.")
                    } else {
                        Some("Connect your keyboard running Custom firmware to restore this backup.")
                    }
                } else {
                    None
                };

                right_card = right_card
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .p_3()
                            .rounded_lg()
                            .bg(rgb(FIELD))
                            .border_1()
                            .border_color(rgb(LINE))
                            .child(detail_row("Type", "Custom 4-Profile".into()))
                            .child(detail_row("Saved", if b.created_at.is_empty() { entry.modified_label.clone() } else { b.created_at.clone() }))
                            .child(detail_row("Firmware", fw_ver))
                            .child(detail_row("USB Polling Rate", rate.into()))
                            .child(detail_row("Analog Gamepad", gp_str.into()))
                            .child(detail_row("Switch Travel Map", sw_str)),
                    )
                    .child(caps_label("PROFILES INCLUDED"))
                    .child(prof_grid)
                    .child(small_text(b.summary()))
                    .child(div().flex_1())
                    .when_some(mismatch_hint, |d, hint| d.child(info_box(hint)))
                    .child(
                        primary(
                            "bak-restore-btn",
                            if restore_armed { "Click again to Restore to Keyboard" } else { "Restore to Keyboard" },
                            can_restore,
                        )
                        .flex()
                        .justify_center()
                        .w_full()
                        .when(restore_armed, |d| d.bg(rgb(WARN)).text_color(rgb(0x1a1a1a)))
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
                        })),
                    );
            }
            BackupKind::Stock(b) => {
                let rt_n = b.rt.iter().filter(|r| r.on).count();
                let macros_n = b.macros.as_ref().map_or(0, |v| v.iter().filter(|m| !m.is_empty()).count());
                let adv_n = b.dks.as_ref().map_or(0, Vec::len)
                    + b.tap_dance.as_ref().map_or(0, Vec::len)
                    + b.key_pairs.as_ref().map_or(0, Vec::len);
                let light_name = b
                    .lighting
                    .as_ref()
                    .map(|l| l.light_info.effect.plain_name())
                    .unwrap_or_else(|| "Not saved".into());
                let comp = match b.competitive_mode {
                    Some(true) => "On",
                    Some(false) => "Off",
                    None => "Not saved",
                };

                let can_restore = !locked && is_stock && app.can_write();
                let mismatch_hint = if mode == UsbMode::CustomLibhmk {
                    Some("This backup is for Stock HE 1.01 firmware. Switch to Stock firmware in General Settings to restore it.")
                } else if !is_stock {
                    Some("Connect your keyboard running Stock HE 1.01 firmware to restore this backup.")
                } else if !app.can_write() {
                    Some("Writes are locked for this unverified firmware version. Enable writes in General Settings first.")
                } else {
                    None
                };

                right_card = right_card
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .p_3()
                            .rounded_lg()
                            .bg(rgb(FIELD))
                            .border_1()
                            .border_color(rgb(LINE))
                            .child(detail_row("Type", "Stock HE 1.01".into()))
                            .child(detail_row("Device", b.device.clone()))
                            .child(detail_row("Firmware", format!("HE {}", b.he_version)))
                            .child(detail_row("Rapid Trigger", format!("{rt_n} keys enabled")))
                            .child(detail_row("Deadzone", format!("{:.2} / {:.2} mm", b.deadzone.top, b.deadzone.bottom)))
                            .child(detail_row("Competitive Mode", comp.into()))
                            .child(detail_row("Lighting", light_name))
                            .child(detail_row("Macros & Advanced", format!("{macros_n} macros · {adv_n} advanced"))),
                    )
                    .child(div().flex_1())
                    .when_some(mismatch_hint, |d, hint| d.child(info_box(hint)))
                    .child(
                        primary(
                            "bak-restore-btn",
                            if restore_armed { "Click again to Restore to Keyboard" } else { "Restore to Keyboard" },
                            can_restore,
                        )
                        .flex()
                        .justify_center()
                        .w_full()
                        .when(restore_armed, |d| d.bg(rgb(WARN)).text_color(rgb(0x1a1a1a)))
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
                        })),
                    );
            }
            BackupKind::Invalid(err) => {
                right_card = right_card
                    .child(info_box("This file could not be loaded as a valid keyboard backup."))
                    .child(small_text(err.clone()));
            }
        }
    } else {
        right_card = right_card.child(body_text("Select a backup on the left to inspect its contents or restore it to your keyboard.", false));
    }

    div()
        .flex()
        .flex_col()
        .gap_4()
        .w_full()
        .child(top_actions)
        .child(div().flex().flex_wrap().items_start().gap_4().w_full().child(left_card.min_w(px(300.))).child(right_card))
}

fn plain_heading(app: &Leiifa, cx: &mut Cx) -> impl IntoElement {
    let is_libhmk = app.conn.usb_mode == UsbMode::CustomLibhmk;
    div()
        .flex()
        .items_center()
        .gap_2()
        .w_full()
        .child(div().text_size(px(17.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(TEXT)).child(app.page.title()))
        .when_some(page_topic(app.page, is_libhmk), |d, t| d.child(help(app, cx, t, 1)))
}

const CONT_RT_TEAL: u32 = 0x14b8a6;
const ADV_DOT_VIOLET: u32 = 0xa78bfa;

fn libhmk_key_adv_tag(st: &madctl::libhmk::LibhmkStatus, k: u8) -> Option<&'static str> {
    let tag_of = |ak: &madctl::libhmk::AdvancedKey| -> Option<&'static str> {
        if ak.kind_id() == 0 {
            return None;
        }
        let hit = ak.key == k
            || matches!(ak.data, madctl::libhmk::AdvancedKeyData::NullBind { secondary_key, .. } if secondary_key == k);
        hit.then(|| match ak.data {
            madctl::libhmk::AdvancedKeyData::NullBind { behavior: 4, .. } => "RS",
            madctl::libhmk::AdvancedKeyData::NullBind { .. } => "SOCD",
            madctl::libhmk::AdvancedKeyData::Dks { .. } => "DKS",
            madctl::libhmk::AdvancedKeyData::TapHold { .. } => "MT",
            madctl::libhmk::AdvancedKeyData::Toggle { .. } => "TGL",
            madctl::libhmk::AdvancedKeyData::Macro { .. } => "Macro",
            madctl::libhmk::AdvancedKeyData::None => "",
        })
        .filter(|s| !s.is_empty())
    };
    st.advanced_keys
        .iter()
        .filter(|ak| ak.layer == 0)
        .find_map(tag_of)
        .or_else(|| st.advanced_keys.iter().find_map(tag_of))
}

fn stock_key_adv_tag(d: &madctl::draft::Perf, m_idx: usize) -> Option<&'static str> {
    let pos = ((m_idx / proto::COLS) as u8, (m_idx % proto::COLS) as u8);
    for p in &d.key_pairs {
        if p.mode != madctl::features::advanced::PairMode::None && (p.key1 == pos || p.key2 == pos) {
            return Some(if p.mode == madctl::features::advanced::PairMode::RappySnappy {
                "RS"
            } else {
                "SOCD"
            });
        }
    }
    for layer in &d.keymap.layers {
        if let Some(&code) = layer.get(m_idx)
            && let Some(adv) = madctl::features::advanced::classify_keycode(code)
        {
            return Some(match adv {
                madctl::features::advanced::AdvancedRef::Dks(_) => "DKS",
                madctl::features::advanced::AdvancedRef::Mt(_) => "MT",
                madctl::features::advanced::AdvancedRef::Tgl(_) => "TGL",
            });
        }
    }
    None
}

/// Compact single-row hardware telemetry strip anchored below the keyboard chassis on `Page::Quick`.
fn quick_telemetry_strip(app: &Leiifa) -> impl IntoElement {
    let is_libhmk = app.conn.usb_mode == UsbMode::CustomLibhmk;

    let (loaded, act_str, rt_n, cont_n, adv_n, adv_cap): (bool, String, usize, usize, usize, usize) = if is_libhmk {
        if let Some(st) = app.libhmk.as_ref() {
            let mut lo = f32::INFINITY;
            let mut hi = f32::NEG_INFINITY;
            for led_idx in 0..madctl::libhmk::NUM_KEYS {
                let mm = madctl::libhmk::display_mm_for(st.actuation[led_idx].actuation_point, app.libhmk_key_travel(led_idx));
                lo = lo.min(mm);
                hi = hi.max(mm);
            }
            let act_label = if (hi - lo).abs() < 0.005 {
                format!("Act {lo:.2} mm")
            } else {
                format!("Act {lo:.2}\u{2013}{hi:.2} mm")
            };
            let rt_count = st.actuation.iter().filter(|a| a.rt_down > 0).count();
            let cont_count = st.actuation.iter().filter(|a| a.rt_down > 0 && a.continuous).count();
            let adv_count = st.advanced_keys.iter().filter(|ak| ak.kind_id() != 0).count();
            (true, act_label, rt_count, cont_count, adv_count, madctl::libhmk::NUM_ADVANCED_KEYS)
        } else {
            (false, "Act \u{2014}".into(), 0, 0, 0, madctl::libhmk::NUM_ADVANCED_KEYS)
        }
    } else if let Some(d) = app.draft() {
        let mut lo = f32::INFINITY;
        let mut hi = f32::NEG_INFINITY;
        let mut rt_count = 0usize;
        for pk in LAYOUT.iter() {
            let m_idx = proto::key_index(pk.row as usize, pk.col as usize);
            if let Some(&mm) = d.actuation.get(m_idx) {
                lo = lo.min(mm);
                hi = hi.max(mm);
            }
            if d.rt.get(m_idx).is_some_and(|r| r.on) {
                rt_count += 1;
            }
        }
        let act_label = if !lo.is_finite() {
            "Act \u{2014}".into()
        } else if (hi - lo).abs() < 0.005 {
            format!("Act {lo:.2} mm")
        } else {
            format!("Act {lo:.2}\u{2013}{hi:.2} mm")
        };
        let adv_count = madctl::draft::advanced_usage(d).total();
        (true, act_label, rt_count, 0, adv_count, madctl::features::advanced::MAX_ADVANCED_KEYS)
    } else {
        (false, "Act \u{2014}".into(), 0, 0, 0, madctl::features::advanced::MAX_ADVANCED_KEYS)
    };

    // Deepest currently pressed Hall-effect key from live polling.
    let deepest: Option<(&'static str, f32)> = app.live.as_ref().and_then(|live| {
        let mut best: Option<(&'static str, f32)> = None;
        if is_libhmk {
            for (led_idx, pk) in LAYOUT.iter().enumerate() {
                if led_idx >= madctl::libhmk::NUM_KEYS {
                    break;
                }
                let m_idx = proto::key_index(pk.row as usize, pk.col as usize);
                if live.get(m_idx).is_some_and(|k| k.status > 5) {
                    let mm = app.libhmk_live_mm(led_idx, m_idx);
                    if best.is_none_or(|(_, cur)| mm > cur) {
                        best = Some((keyboard::short_label(pk), mm));
                    }
                }
            }
        } else {
            for pk in LAYOUT.iter() {
                let m_idx = proto::key_index(pk.row as usize, pk.col as usize);
                if let Some(depth) = live.get(m_idx).map(|k| k.depth).filter(|&d| d > 0.05)
                    && best.is_none_or(|(_, cur)| depth > cur)
                {
                    best = Some((keyboard::short_label(pk), depth));
                }
            }
        }
        best
    });

    let (live_dot, live_text, live_fg, live_bg, live_border, live_glow): (u32, String, u32, u32, u32, bool) =
        if let Some((lbl, mm)) = deepest {
            (OK, format!("{lbl} \u{00b7} {mm:.2} mm"), OK, OK_BG, OK_BORDER, true)
        } else if is_libhmk && app.libhmk.is_some() {
            (OK, format!("{} Live", hmk_rate_label(app).unwrap_or("1 kHz")), OK, OK_BG, OK_BORDER, false)
        } else if is_libhmk {
            (WARN, "Syncing\u{2026}".into(), MUTED, SURFACE_CHROME, LINE_SUBTLE, false)
        } else if app.conn.connected {
            (OK, "Live".into(), OK, OK_BG, OK_BORDER, false)
        } else {
            (FAINT, "Offline".into(), MUTED, SURFACE_CHROME, LINE_SUBTLE, false)
        };

    let telem_pill = |dot: Option<u32>, text: String, fg: u32, bg_col: u32, border_col: u32, bold: bool, glow: bool| {
        div()
            .flex()
            .flex_none()
            .flex_basis(Length::Auto)
            .items_center()
            .gap(px(6.))
            .h(px(26.))
            .px(px(9.))
            .rounded_full()
            .bg(rgb(bg_col))
            .border_1()
            .border_color(rgb(border_col))
            .when_some(dot, |d, col| {
                d.child(
                    div()
                        .size(px(6.))
                        .flex_none()
                        .rounded_full()
                        .bg(rgb(col))
                        .when(glow, |dot_el| {
                            dot_el.shadow(vec![BoxShadow {
                                color: rgba(0x4ade8099).into(),
                                offset: point(px(0.), px(0.)),
                                blur_radius: px(6.),
                                spread_radius: px(1.),
                            }])
                        }),
                )
            })
            .child(
                div()
                    .font_family(MONO_FONT)
                    .text_size(px(11.))
                    .font_weight(if bold { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                    .text_color(rgb(fg))
                    .whitespace_nowrap()
                    .child(text),
            )
    };

    let rt_active = loaded && rt_n > 0;
    let rt_text = if rt_active {
        format!("RT \u{00b7} {rt_n} {}", if rt_n == 1 { "key" } else { "keys" })
    } else {
        "RT \u{00b7} Off".to_string()
    };

    let mut left_pills = div()
        .flex()
        .flex_none()
        .flex_basis(Length::Auto)
        .items_center()
        .gap(px(6.))
        .child(telem_pill(
            None,
            act_str,
            if loaded { BODY } else { MUTED },
            SURFACE_CHROME,
            LINE_SUBTLE,
            false,
            false,
        ))
        .child(telem_pill(
            Some(if rt_active { accent() } else { FAINT }),
            rt_text,
            if rt_active { TEXT } else { MUTED },
            SURFACE_CHROME,
            if rt_active { LINE } else { LINE_SUBTLE },
            rt_active,
            false,
        ));

    if is_libhmk && loaded && cont_n > 0 {
        left_pills = left_pills.child(telem_pill(
            Some(CONT_RT_TEAL),
            format!("Cont. RT \u{00b7} {cont_n}"),
            TEXT,
            SURFACE_CHROME,
            LINE,
            true,
            false,
        ));
    }

    if loaded {
        let adv_active = adv_n > 0;
        left_pills = left_pills.child(telem_pill(
            adv_active.then_some(ADV_DOT_VIOLET),
            if adv_active { format!("Adv \u{00b7} {adv_n}") } else { format!("Adv \u{00b7} 0/{adv_cap}") },
            if adv_active { TEXT } else { MUTED },
            SURFACE_CHROME,
            if adv_active { LINE } else { LINE_SUBTLE },
            adv_active,
            false,
        ));
    }

    div()
        .flex()
        .flex_none()
        .flex_basis(Length::Auto)
        .items_center()
        .justify_between()
        .gap_2()
        .w_full()
        .h(px(28.))
        .child(left_pills)
        .child(telem_pill(Some(live_dot), live_text, live_fg, live_bg, live_border, live_glow, live_glow))
}

fn quick_selection_status(app: &Leiifa) -> (Option<u32>, String, u32, bool, bool) {
    let n = app.selected.len();
    if n == 0 {
        return (
            None,
            "Click or drag keys above to tune \u{00b7} Press any key to test travel".into(),
            MUTED,
            false,
            false,
        );
    }

    let is_libhmk = app.conn.usb_mode == UsbMode::CustomLibhmk;

    if n == 1 {
        let m_idx = *app.selected.iter().next().unwrap();
        let found = LAYOUT
            .iter()
            .enumerate()
            .find(|(_, pk)| proto::key_index(pk.row as usize, pk.col as usize) == m_idx);
        let key_lbl = found.map(|(_, pk)| keyboard::short_label(pk)).unwrap_or("Key");

        if is_libhmk {
            if let (Some((led_idx, _)), Some(st)) = (found, app.libhmk.as_ref())
                && led_idx < madctl::libhmk::NUM_KEYS
            {
                let a = st.actuation[led_idx];
                let travel = app.libhmk_key_travel(led_idx);
                let act_mm = madctl::libhmk::display_mm_for(a.actuation_point, travel);
                let rt_part = if a.rt_down > 0 {
                    let down = madctl::libhmk::display_mm_for(a.rt_down, travel);
                    let cont = if a.continuous { " (Cont.)" } else { "" };
                    if a.rt_up > 0 && a.rt_up != a.rt_down {
                        let up = madctl::libhmk::display_mm_for(a.rt_up, travel);
                        format!("RT {down:.2}/{up:.2} mm{cont}")
                    } else {
                        format!("RT {down:.2} mm{cont}")
                    }
                } else {
                    "RT Off".to_string()
                };
                let mut txt = format!("{key_lbl} \u{00b7} Act {act_mm:.2} mm \u{00b7} {rt_part}");
                if let Some(adv) = libhmk_key_adv_tag(st, led_idx as u8) {
                    txt.push_str(" \u{00b7} ");
                    txt.push_str(adv);
                }
                let dot = if a.rt_down > 0 && a.continuous { CONT_RT_TEAL } else { accent() };
                return (Some(dot), txt, TEXT, true, true);
            }
        } else if let Some(d) = app.draft() {
            let act_mm = d.actuation.get(m_idx).copied().unwrap_or(0.0);
            let rt_part = if let Some(r) = d.rt.get(m_idx).copied()
                && r.on
            {
                if madctl::draft::same_mm(r.press, r.release) {
                    format!("RT {:.2} mm", r.press)
                } else {
                    format!("RT {:.2}/{:.2} mm", r.press, r.release)
                }
            } else {
                "RT Off".to_string()
            };
            let mut txt = format!("{key_lbl} \u{00b7} Act {act_mm:.2} mm \u{00b7} {rt_part}");
            if let Some(adv) = stock_key_adv_tag(d, m_idx) {
                txt.push_str(" \u{00b7} ");
                txt.push_str(adv);
            }
            return (Some(accent()), txt, TEXT, true, true);
        }
        return (Some(accent()), format!("{key_lbl} selected"), TEXT, true, false);
    }

    // Multiple keys selected
    if is_libhmk {
        if let Some(st) = app.libhmk.as_ref() {
            let mut total = 0usize;
            let mut lo = f32::INFINITY;
            let mut hi = f32::NEG_INFINITY;
            let mut rt_on = 0usize;
            for (led_idx, pk) in LAYOUT.iter().enumerate() {
                if led_idx >= madctl::libhmk::NUM_KEYS {
                    break;
                }
                let m_idx = proto::key_index(pk.row as usize, pk.col as usize);
                if app.selected.contains(&m_idx) {
                    total += 1;
                    let a = st.actuation[led_idx];
                    let mm = madctl::libhmk::display_mm_for(a.actuation_point, app.libhmk_key_travel(led_idx));
                    lo = lo.min(mm);
                    hi = hi.max(mm);
                    if a.rt_down > 0 {
                        rt_on += 1;
                    }
                }
            }
            if total > 0 {
                let act_part = if (hi - lo).abs() < 0.005 {
                    format!("Act {lo:.2} mm")
                } else {
                    "Act mixed".to_string()
                };
                let rt_part = if rt_on == 0 {
                    "RT Off".to_string()
                } else {
                    format!("RT on {rt_on}/{total}")
                };
                return (
                    Some(accent()),
                    format!("{total} keys \u{00b7} {act_part} \u{00b7} {rt_part}"),
                    TEXT,
                    true,
                    true,
                );
            }
        }
    } else if let Some(d) = app.draft() {
        let mut total = 0usize;
        let mut lo = f32::INFINITY;
        let mut hi = f32::NEG_INFINITY;
        let mut rt_on = 0usize;
        for &m_idx in &app.selected {
            if let Some(&mm) = d.actuation.get(m_idx) {
                total += 1;
                lo = lo.min(mm);
                hi = hi.max(mm);
                if d.rt.get(m_idx).is_some_and(|r| r.on) {
                    rt_on += 1;
                }
            }
        }
        if total > 0 {
            let act_part = if (hi - lo).abs() < 0.005 {
                format!("Act {lo:.2} mm")
            } else {
                "Act mixed".to_string()
            };
            let rt_part = if rt_on == 0 {
                "RT Off".to_string()
            } else {
                format!("RT on {rt_on}/{total}")
            };
            return (
                Some(accent()),
                format!("{total} keys \u{00b7} {act_part} \u{00b7} {rt_part}"),
                TEXT,
                true,
                true,
            );
        }
    }

    (Some(accent()), format!("{n} keys selected"), TEXT, true, false)
}

fn studio_selection_bar(app: &Leiifa, cx: &mut Cx, with_selection: bool) -> impl IntoElement {
    let n = app.selected.len();
    let is_libhmk = app.conn.usb_mode == UsbMode::CustomLibhmk;
    let is_hmk_per_key = is_libhmk && app.libhmk.as_ref().and_then(|s| s.rgb).is_some_and(|r| r.base_mode == 3);
    let is_stock_custom = !is_libhmk && app.draft().is_some_and(|d| d.light.effect == Effect::Custom);
    let show_sel_btns = with_selection && (app.page != Page::Lighting || is_stock_custom || is_hmk_per_key || n > 0);

    let (dot_col, status_txt, status_col, status_bold, status_mono): (Option<u32>, String, u32, bool, bool) =
        if app.page == Page::Quick {
            quick_selection_status(app)
        } else if app.page == Page::Switch && app.calib.is_some() {
            (Some(WARN), "Calibrating — press each amber key all the way down until green".into(), WARN, true, false)
        } else if app.page == Page::Switch && app.libhmk_cal.is_some() {
            (Some(WARN), "Calibrating — press each highlighted key all the way down".into(), WARN, true, false)
        } else if !is_libhmk && app.page == Page::Advanced && app.adv_editor.is_some() {
            (Some(accent()), "Click a key above to assign it to the editor".into(), TEXT, true, false)
        } else if n > 0 {
            (Some(accent()), format!("{n} {} selected", if n == 1 { "key" } else { "keys" }), TEXT, true, false)
        } else {
            let hint = match app.page {
                Page::Lighting => "Select keys above to paint per-key colours",
                Page::Remap => "Select a key above to remap",
                Page::Advanced => "Select keys above to configure an advanced key",
                Page::Switch if is_libhmk => "Select keys above to set switch travel",
                Page::Switch => "Select keys above to set switch type",
                _ => "Select keys above to edit",
            };
            (None, hint.into(), MUTED, false, false)
        };

    div()
        .flex()
        .flex_none()
        .flex_basis(Length::Auto)
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_3()
        .w_full()
        .min_h(px(40.))
        .px_3()
        .py(px(5.))
        .rounded_lg()
        .bg(rgb(SURFACE_CHROME))
        .border_1()
        .border_color(rgb(LINE_SUBTLE))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(TEXT)).whitespace_nowrap().child(app.page.title()))
                        .when_some(page_topic(app.page, is_libhmk), |d, t| d.child(help(app, cx, t, 1))),
                )
                .child(div().w(px(1.)).h(px(16.)).bg(rgb(LINE)))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .min_w_0()
                        .when_some(dot_col, |d, col| d.child(div().size(px(6.)).flex_none().rounded_full().bg(rgb(col))))
                        .child(
                            div()
                                .when(status_mono, |d| d.font_family(MONO_FONT))
                                .text_size(px(if status_mono { 12. } else { 12.5 }))
                                .font_weight(if status_bold { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                                .text_color(rgb(status_col))
                                .when(status_mono, |d| d.whitespace_nowrap())
                                .child(status_txt),
                        ),
                ),
        )
        .when(show_sel_btns, |d| {
            let seg_btn = |id: &'static str, lbl: &'static str, enabled: bool| {
                let el = div()
                    .id(id)
                    .h(px(24.))
                    .px_2()
                    .rounded_sm()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(11.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(if enabled { BODY } else { FAINT }))
                    .when(enabled, |d| d.cursor_pointer().hover(|s| s.text_color(rgb(TEXT))))
                    .child(lbl);
                fx::hover_bg(el, id, None, PANEL_HI, enabled)
            };
            let grp_btn = |id: &'static str, lbl: &'static str, g: KeyGroup, cx: &mut Cx| {
                seg_btn(id, lbl, true).on_click(cx.listener(move |this, _, _, cx| {
                    this.select_key_group(g);
                    cx.notify();
                }))
            };
            d.child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(2.))
                    .p(px(2.))
                    .rounded_md()
                    .bg(rgb(FIELD))
                    .border_1()
                    .border_color(rgb(LINE_SUBTLE))
                    .child(grp_btn("sel-wasd", "WASD", KeyGroup::Wasd, cx))
                    .child(grp_btn("sel-alphas", "Alphas", KeyGroup::Alphas, cx))
                    .child(grp_btn("sel-mods", "Modifiers", KeyGroup::Modifiers, cx))
                    .child(div().w(px(1.)).h(px(14.)).mx(px(2.)).bg(rgb(LINE)))
                    .child(seg_btn("all", "All", true).on_click(cx.listener(|this, _, _, cx| {
                        this.select_all();
                        cx.notify();
                    })))
                    .child(seg_btn("none", "Clear", n > 0).on_click(cx.listener(|this, _, _, cx| {
                        if !this.selected.is_empty() {
                            this.clear_selection();
                            cx.notify();
                        }
                    }))),
            )
        })
}

// ---------------------------------------------------------------- value controls

/// Slider: vertical (actuation, accent from the top down to the thumb, `len`
/// px tall) or horizontal (fills the space it's given, so it never pushes the
/// number box out of the card).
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
        .id(("slider", f as usize))
        .relative()
        .map(|d| if vertical { d.flex_none().w(px(18.)).h(px(len)) } else { d.flex_1().min_w(px(60.)).h(px(18.)) })
        .when(on, |d| d.cursor_pointer())
        .child(
            canvas(
                move |b, _, _| {
                    store.borrow_mut().insert(f, b);
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full(),
        )
        .map(|d| {
            if vertical {
                let pos = fr * len;
                d.child(track.left(px(7.)).top_0().w(px(4.)).h(px(len)))
                    .when(on && frac.is_some(), |d| d.child(fill.left(px(7.)).top_0().w(px(4.)).h(px(pos))))
                    .child(thumb.left(px(1.)).top(px((pos - 8.0).clamp(0.0, len - 16.0))))
            } else {
                d.child(track.top(px(7.)).left_0().right_0().h(px(4.)))
                    .when(on && frac.is_some(), |d| d.child(fill.top(px(7.)).left_0().h(px(4.)).w(relative(fr))))
                    .child(thumb.top(px(1.)).left(relative(fr)).ml(px(-8.)))
            }
        })
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                this.start_slider(f, vertical, e.position);
                cx.notify();
            }),
        )
}

/// Recessed monospace number well with inline unit (`mm` / `%`) and stacked chevron steppers.
fn number_box(app: &Leiifa, f: Field, cx: &mut Cx) -> impl IntoElement {
    let on = app.field_enabled(f);
    let pct = f.is_percent();
    let editing = app.editing.as_ref().filter(|(e, _)| *e == f).map(|(_, t)| t.clone());
    let text = match (editing.clone(), app.value(f)) {
        (Some(t), _) => format!("{t}|"),
        (None, Val::Same(v)) if pct => format!("{v:.0}"),
        (None, Val::Same(v)) => format!("{v:.2}"),
        (None, Val::Mixed(..)) => "mixed".into(),
        (None, Val::None) => "–".into(),
    };
    let arrow = |n: usize, g: &'static str, dir: f32| {
        div()
            .id(("step", f as usize * 2 + n))
            .w(px(20.))
            .h(px(14.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_sm()
            .when(on, |d| d.cursor_pointer().hover(|s| s.bg(rgb(PANEL_HOVER))))
            .child(icon(g).size(px(12.)).text_color(rgb(if on { BODY } else { FAINT })))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.editing = None;
                this.step_field(f, dir);
                cx.notify();
            }))
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .w(px(if pct { 94. } else { 108. }))
        .h(px(34.))
        .pl(px(10.))
        .pr(px(3.))
        .rounded_md()
        .bg(rgb(FIELD))
        .border_1()
        .border_color(rgb(if editing.is_some() { accent() } else { LINE }))
        .child(
            div()
                .id(("num", f as usize))
                .flex_1()
                .min_w_0()
                .h_full()
                .pr(px(6.))
                .flex()
                .items_center()
                .justify_between()
                .gap_1()
                .when(on, |d| d.cursor_text())
                .child(
                    div()
                        .font_family(MONO_FONT)
                        .text_size(px(13.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(if on { TEXT } else { FAINT }))
                        .child(text),
                )
                .child(
                    div()
                        .font_family(MONO_FONT)
                        .text_size(px(11.5))
                        .text_color(rgb(if on { MUTED } else { FAINT }))
                        .child(if pct { "%" } else { "mm" }),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.start_editing(f);
                    cx.notify();
                })),
        )
        .child(div().w(px(1.)).h(px(18.)).mr(px(2.)).bg(rgb(LINE_SUBTLE)))
        .child(div().flex().flex_col().child(arrow(0, glyph::CHEV_UP, 1.0)).child(arrow(1, glyph::CHEV_DOWN, -1.0)))
}

// ---------------------------------------------------------------- cards

fn actuation_card(app: &Leiifa, cx: &mut Cx, full: bool) -> Div {
    let on = app.field_enabled(Field::Actuation);
    let (_, max, step) = app.range(Field::Actuation);
    let depth = app.value(Field::Actuation).thumb().unwrap_or(0.0);
    card()
        .child(card_title(if full { "Set Actuation Point" } else { "Actuation Point" }, false, on).child(help(app, cx, Topic::Actuation, 0)))
        .child(body_text(
            if full {
                "How far a key goes down before it counts as pressed. Less = faster, but easier to press by accident."
            } else {
                "Set how far down the selected keys go before they count as pressed."
            },
            on,
        ))
        .when(full && on, |d| {
            d.child(
                div().pt_1().child(caps_label("CHANGING ACTUATION POINT FOR")).child(
                    div()
                        .text_size(px(15.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(accent()))
                        .child(format!("{} {}", app.selected.len(), if app.selected.len() == 1 { "key" } else { "keys" })),
                ),
            )
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap_4()
                .pt_2()
                .child(div().when(!on, |d| d.opacity(0.45)).child(app.art.picture(app.sel_switch(), 104.0, if on { depth } else { 0.0 })))
                .child(div().flex_1())
                .child(slider(app, Field::Actuation, true, 150.0, cx))
                .child(number_box(app, Field::Actuation, cx)),
        )
        .when(on, |d| {
            d.child(
                mono_text(format!("Range 0.10 – {max:.2} mm · {step:.2} mm step"))
                    .text_size(px(11.5))
                    .text_color(rgb(MUTED)),
            )
        })
}

fn rt_card(app: &Leiifa, cx: &mut Cx, title: &str, with_toggle: bool) -> Div {
    let has_sel = app.field_enabled(Field::RtPress);
    let enabled = app.rt_on();
    let live = has_sel && enabled == Some(true);
    let split = app.rt_split();
    let mut c = card();
    if with_toggle {
        c = c.child(
            div().flex().items_center().child(card_title(title, false, has_sel).child(help(app, cx, Topic::RapidTrigger, 0))).child(div().flex_1()).child(
                div().id("rt-toggle").when(has_sel, |d| d.cursor_pointer()).child(toggle(enabled, has_sel)).on_click(cx.listener(
                    |this, _, _, cx| {
                        let now = this.rt_on().unwrap_or(false);
                        this.set_rt_on(!now);
                        cx.notify();
                    },
                )),
            ),
        );
        c = c.child(body_text(
            "When on, a key presses again as soon as it starts moving down, and lets go as soon as it starts moving up.",
            has_sel,
        ));
    } else {
        c = c.child(card_title(title, false, live).child(help(app, cx, Topic::RtSensitivity, 0)));
    }
    c.child(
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
                    .text_color(rgb(if live { TEXT } else { MUTED }))
                    .child("Separate press and release")
                    .child(help(app, cx, Topic::RtSplit, 0)),
            )
            .child(div().flex_1())
            .child(div().id("rt-split").when(live, |d| d.cursor_pointer()).child(toggle(Some(live && split), live)).on_click(
                cx.listener(|this, _, _, cx| {
                    if this.rt_on() == Some(true) {
                        let s = this.rt_split();
                        this.set_rt_split(!s);
                        cx.notify();
                    }
                }),
            )),
    )
    .child(div().pt_2().child(caps_label(if split && live { "PRESS AGAIN AFTER MOVING DOWN" } else { "SENSITIVITY" })))
    .child(div().flex().items_center().gap_3().child(rt_slider(app, Field::RtPress, live, cx)).child(number_box(app, Field::RtPress, cx)))
    .when(split && live, |d| {
        d.child(div().pt_1().child(caps_label("LET GO AFTER MOVING UP")))
            .child(div().flex().items_center().gap_3().child(rt_slider(app, Field::RtRelease, live, cx)).child(number_box(app, Field::RtRelease, cx)))
    })
    .child(div().flex().gap_3().child(div().flex_1().flex().justify_between().child(chip("HIGH")).child(chip("LOW"))).child(div().flex_none().w(px(108.))))
}

fn rt_slider(app: &Leiifa, f: Field, live: bool, cx: &mut Cx) -> impl IntoElement {
    div().flex().flex_1().min_w(px(60.)).when(!live, |d| d.opacity(0.5)).child(slider(app, f, false, 200.0, cx))
}

fn competitive_card(app: &Leiifa, cx: &mut Cx) -> Div {
    let loaded = app.draft().is_some();
    let on = app.competitive();
    card()
        .child(
            div().flex().items_center().child(card_title("Competitive Mode", false, true).child(help(app, cx, Topic::Competitive, 0))).child(div().flex_1()).child(
                div().id("comp").when(loaded, |d| d.cursor_pointer()).child(toggle(Some(on), loaded)).on_click(cx.listener(
                    |this, _, _, cx| {
                        let on = this.competitive();
                        this.set_competitive(!on);
                        cx.notify();
                    },
                )),
            ),
        )
        .child(body_text(
            "Puts response speed first. Rapid trigger can go down to 0.01 mm and the actuation point moves in 0.01 mm steps. Whole keyboard.",
            true,
        ))
}

fn false_touch_card(app: &Leiifa, cx: &mut Cx) -> Div {
    let loaded = app.draft().is_some();
    let on = app.draft().is_some_and(|d| d.false_touch);
    card()
        .min_h(px(0.))
        .child(
            div().flex().items_center().child(card_title("False-touch prevention", false, true).child(help(app, cx, Topic::FalseTouch, 0))).child(div().flex_1()).child(
                div().id("ftp").when(loaded, |d| d.cursor_pointer()).child(toggle(Some(on), loaded)).on_click(cx.listener(
                    |this, _, _, cx| {
                        let on = this.draft().is_some_and(|d| d.false_touch);
                        this.set_false_touch(!on);
                        cx.notify();
                    },
                )),
            ),
        )
        .child(body_text("Smooths readings near the bottom of a press so desk bumps or a wobbly switch don't cause a stray press.", true))
}

fn deadzone_card(app: &Leiifa, cx: &mut Cx) -> Div {
    card()
        .min_h(px(0.))
        .child(card_title("Deadzone", false, true).child(help(app, cx, Topic::Deadzone, 0)))
        .child(body_text("Travel the whole keyboard ignores: just under the resting key, and just above the bottom.", true))
        .child(caps_label("AT THE TOP"))
        .child(div().flex().items_center().gap_3().child(slider(app, Field::DzTop, false, 200.0, cx)).child(number_box(app, Field::DzTop, cx)))
        .child(caps_label("AT THE BOTTOM"))
        .child(
            div().flex().items_center().gap_3().child(slider(app, Field::DzBottom, false, 200.0, cx)).child(number_box(app, Field::DzBottom, cx)),
        )
}

fn live_card(app: &Leiifa, cx: &mut Cx) -> Div {
    let sel = !app.selected.is_empty();
    let mut c = card().child(card_title("Visual Feedback", false, true).child(help(app, cx, Topic::VisualFeedback, 0)));
    if !app.conn.connected {
        return c.child(body_text("Connect the keyboard to see how far down your keys go.", false));
    }
    c = c.child(body_text(
        if sel { "Press the selected keys to see how far down they go. The switch moves with your first selected key." } else { "Select keys, then press them to see how far down they go." },
        true,
    ));
    if let (Some(l), true) = (&app.live, sel) {
        let first = *app.selected.iter().next().unwrap();
        let types = app.types();
        let d0 = l.get(first).map_or(0.0, |k| k.depth);
        let mut rows = div().flex().flex_col().gap_2().flex_1();
        for &i in app.selected.iter().take(6) {
            let d = l.get(i).map_or(0.0, |k| k.depth);
            let act = app.draft().map(|p| p.actuation[i]).unwrap_or(0.0);
            let travel = types.and_then(|t| switches::get(t[i])).map(|s| s.travel_max).unwrap_or(3.5);
            let down = d >= act && d > 0.05;
            let label = madctl::draft::key_name(i);
            let w = 150.0;
            rows = rows.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .text_size(px(13.))
                    .child(div().w(px(56.)).font_weight(FontWeight::BOLD).child(label))
                    .child(
                        div()
                            .relative()
                            .w(px(w))
                            .h(px(8.))
                            .rounded_full()
                            .bg(rgb(TRACK))
                            .child(div().absolute().left_0().top_0().h(px(8.)).w(px((d / travel).clamp(0.0, 1.0) * w)).rounded_full().bg(rgb(if down { accent() } else { 0x8a8c93 })))
                            .child(div().absolute().top(px(-3.)).left(px((act / travel).clamp(0.0, 1.0) * w)).w(px(2.)).h(px(14.)).bg(rgb(TEXT))),
                    )
                    .child(mono_text(format!("{d:.2} mm")).w(px(66.)))
                    .when(down, |d| d.child(chip("PRESSED"))),
            );
        }
        if app.selected.len() > 6 {
            rows = rows.child(small_text(format!("+{} more keys selected", app.selected.len() - 6)));
        }
        c = c.child(
            div()
                .flex()
                .items_center()
                .gap_4()
                .child(app.art.picture(types.map_or(4, |t| t[first]), 96.0, d0))
                .child(rows),
        );
        c = c.child(div().flex_1()).child(small_text(format!("White line = actuation point · {} readings", app.live_reads)));
    }
    c
}

// ---------------------------------------------------------------- pages

fn quick(app: &Leiifa, cx: &mut Cx) -> impl IntoElement {
    div()
        .flex()
        .flex_wrap()
        .gap_4()
        .w_full()
        .child(actuation_card(app, cx, false).min_w(px(290.)))
        .child(rt_card(app, cx, "Rapid Trigger", true).min_w(px(290.)))
        .child(competitive_card(app, cx).min_w(px(290.)))
}

fn actuation(app: &Leiifa, cx: &mut Cx) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_4()
        .w_full()
        .child(div().flex().flex_wrap().gap_4().w_full().child(actuation_card(app, cx, true).min_w(px(300.))).child(live_card(app, cx).min_w(px(300.))))
        .child(div().flex().flex_wrap().gap_4().w_full().child(deadzone_card(app, cx).min_w(px(300.))).child(false_touch_card(app, cx).min_w(px(300.))))
}

fn rapid(app: &Leiifa, cx: &mut Cx) -> impl IntoElement {
    let has_sel = !app.selected.is_empty();
    let enabled = app.rt_on();
    div()
        .flex()
        .flex_wrap()
        .gap_4()
        .w_full()
        .child(
            card()
                .min_w(px(290.))
                .child(
                    div().flex().items_center().child(card_title("Enable Rapid Trigger", false, has_sel).child(help(app, cx, Topic::RapidTrigger, 0))).child(div().flex_1()).child(
                        div().id("rt-toggle2").when(has_sel, |d| d.cursor_pointer()).child(toggle(enabled, has_sel)).on_click(cx.listener(
                            |this, _, _, cx| {
                                let now = this.rt_on().unwrap_or(false);
                                this.set_rt_on(!now);
                                cx.notify();
                            },
                        )),
                    ),
                )
                .child(body_text(
                    "Rapid trigger presses and lets go of a key as soon as it changes direction, instead of at a fixed point. It starts working past the actuation point.",
                    has_sel,
                ))
                .child(
                    div()
                        .flex()
                        .gap_1()
                        .text_size(px(13.))
                        .font_weight(FontWeight::BOLD)
                        .child("ON FOR")
                        .child(div().font_family(MONO_FONT).text_color(rgb(accent())).child(format!("{}", app.rt_on_count())))
                        .child("KEYS"),
                ),
        )
        .child(rt_card(app, cx, "Rapid Trigger Sensitivity", false).min_w(px(290.)))
        .child(
            card()
                .min_w(px(290.))
                .child(card_title("How it works", false, true))
                .child(body_text(
                    "Lower numbers react to smaller movements (more sensitive). With separate press and release, you choose how far the key has to come up to let go, and how far it has to go down again to press again.",
                    true,
                ))
                .child(div().flex_1())
                .child(info_box("Rapid trigger turns off when the key is fully released, so the actuation point still decides the first press.")),
        )
}

// ---------------------------------------------------------------- lighting

fn rgb_hex_u32(c: Rgb) -> u32 {
    ((c.r as u32) << 16) | ((c.g as u32) << 8) | (c.b as u32)
}

/// Groups the 21 firmware effects into 7 clean families matching the reference's
/// spacious 2-column EFFECT SELECTION + EFFECT PARAMETERS ("<Family> look") layout.
struct EffectFamily {
    name: &'static str,
    look_label: &'static str,
    icon: &'static str,
    effects: &'static [Effect],
}

const FAMILIES: &[EffectFamily] = &[
    EffectFamily {
        name: "Custom",
        look_label: "Custom",
        icon: glyph::FX_CUSTOM,
        effects: &[Effect::Custom],
    },
    EffectFamily {
        name: "Static",
        look_label: "Static look",
        icon: glyph::FX_STATIC,
        effects: &[Effect::Solid, Effect::Focus, Effect::GradientUpDown, Effect::GradientLeftRight],
    },
    EffectFamily {
        name: "Breathing",
        look_label: "Breathing look",
        icon: glyph::FX_BREATH,
        effects: &[Effect::Breathing, Effect::HueBreathing],
    },
    EffectFamily {
        name: "Wave",
        look_label: "Wave look",
        icon: glyph::FX_WAVE,
        effects: &[Effect::BandWhite, Effect::BandBright, Effect::HueWave, Effect::DigitalRain],
    },
    EffectFamily {
        name: "Cycle",
        look_label: "Cycle look",
        icon: glyph::FX_CYCLE,
        effects: &[
            Effect::RainbowCycle,
            Effect::RainbowPinwheel,
            Effect::RainbowPinwheels,
            Effect::PinwheelWhite,
            Effect::SpiralWhite,
            Effect::Christmas,
        ],
    },
    EffectFamily {
        name: "Reactive",
        look_label: "Reactive look",
        icon: glyph::FX_REACTIVE,
        effects: &[Effect::Reactive, Effect::ReactiveCross, Effect::FingertipRainbow],
    },
    EffectFamily {
        name: "Off",
        look_label: "Off",
        icon: glyph::FX_OFF,
        effects: &[Effect::Off],
    },
];

fn family_of(e: Effect) -> Option<&'static EffectFamily> {
    FAMILIES.iter().find(|f| f.effects.contains(&e))
}

/// 2 rows × 6 large circular swatches (Black/Off + the 10 library presets + White).
const QUICK_SWATCHES: [[Rgb; 6]; 2] = [
    [
        Rgb::BLACK,
        PRESET_COLORS[8], // blue #3c7eff
        PRESET_COLORS[7], // green #00b42a
        PRESET_COLORS[6], // lime #9fdb1d
        PRESET_COLORS[5], // yellow #fadc19
        PRESET_COLORS[2], // coral #f76965
    ],
    [
        PRESET_COLORS[0], // magenta #d91ad9
        PRESET_COLORS[1], // pink #f5319d
        PRESET_COLORS[3], // orange #ff7d00
        PRESET_COLORS[4], // gold #f7ba1e
        PRESET_COLORS[9], // purple #722ed1
        Rgb::new(0xff, 0xff, 0xff),
    ],
];

fn dropdown_trigger(app: &Leiifa, menu: LightMenu, label: String, bg_col: u32, enabled: bool, cx: &mut Cx) -> Stateful<Div> {
    let open = app.light_menu == Some(menu);
    let store = app.menu_bounds.clone();
    div()
        .id(("dd-trig", menu as usize))
        .relative()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .w_full()
        .h(px(36.))
        .px_3()
        .rounded_md()
        .bg(rgb(bg_col))
        .border_1()
        .border_color(rgb(if open { accent() } else { LINE }))
        .when(!enabled, |d| d.opacity(0.45))
        .when(enabled, |d| d.cursor_pointer().hover(|s| s.border_color(rgb(if open { accent() } else { MUTED }))))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(13.))
                .text_color(rgb(if enabled { TEXT } else { FAINT }))
                .whitespace_nowrap()
                .overflow_hidden()
                .child(label),
        )
        .child(icon(if open { glyph::CHEV_UP } else { glyph::CHEV_DOWN }).size(px(16.)).text_color(rgb(MUTED)))
        .child(
            canvas(
                move |b, _, _| {
                    store.borrow_mut().insert(menu, b);
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full(),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                if enabled {
                    this.light_menu = if this.light_menu == Some(menu) { None } else { Some(menu) };
                    cx.notify();
                }
            }),
        )
}

fn light_dropdown_overlay(app: &Leiifa, cx: &mut Cx, vw: f32, vh: f32) -> Option<AnyElement> {
    let menu = app.light_menu?;
    let b = app.menu_bounds.borrow().get(&menu).copied()?;
    let cur = app.draft().map(|d| d.light.effect);
    let items: Vec<Effect> = match menu {
        LightMenu::AllEffects => EFFECTS.iter().map(|i| i.effect).collect(),
        LightMenu::FamilyLook => cur.and_then(family_of).map(|f| f.effects.to_vec()).unwrap_or_default(),
    };
    if items.is_empty() {
        return None;
    }
    const M: f32 = 8.0;
    let w = f32::from(b.size.width).max(220.0);
    let (bx, by, bh) = (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.height));
    let max_h = 360.0f32;
    let est_h = (items.len() as f32 * 34.0 + 12.0).min(max_h);
    let below = by + bh + 6.0;
    let top = if below + est_h > vh - M { (by - 6.0 - est_h).max(M) } else { below };
    let left = bx.clamp(M, (vw - w - M).max(M));

    let rows = items.into_iter().map(|eff| {
        let active = cur == Some(eff);
        let id = eff.id() as usize;
        let row = div()
            .id(("dd-item", menu as usize * 64 + id))
            .flex()
            .items_center()
            .justify_between()
            .w_full()
            .h(px(34.))
            .px_3()
            .rounded_md()
            .cursor_pointer()
            .text_size(px(13.))
            .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
            .text_color(rgb(if active { accent() } else { TEXT }))
            .child(eff.plain_name())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.set_light_effect(eff);
                    this.light_menu = None;
                    cx.notify();
                }),
            );
        if active {
            row.bg(rgb(PANEL_HI))
        } else {
            fx::hover_bg(row, format!("dd-{}-{id}", menu as usize), None, PANEL_HI, true)
        }
    });

    let panel = div()
        .id("light-dd-pop")
        .absolute()
        .left(px(left))
        .top(px(top))
        .w(px(w))
        .max_h(px(max_h))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .p(px(6.))
        .rounded_lg()
        .bg(rgb(PANEL_HI))
        .border_1()
        .border_color(rgb(LINE))
        .shadow_lg()
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .children(rows);
    Some(panel.into_any_element())
}

fn plain_number_box(app: &Leiifa, f: Field, bg_col: u32, cx: &mut Cx) -> impl IntoElement {
    let on = app.field_enabled(f);
    let editing = app.editing.as_ref().filter(|(e, _)| *e == f).map(|(_, t)| t.clone());
    let text = match (editing.clone(), app.value(f)) {
        (Some(t), _) => format!("{t}|"),
        (None, Val::Same(v)) => format!("{v:.0}"),
        (None, Val::Mixed(..)) => "–".into(),
        (None, Val::None) => "–".into(),
    };
    div()
        .id(("pnum", f as usize))
        .flex_none()
        .w(px(72.))
        .h(px(30.))
        .px(px(9.))
        .rounded_md()
        .bg(rgb(bg_col))
        .border_1()
        .border_color(rgb(if editing.is_some() { accent() } else { LINE }))
        .flex()
        .items_center()
        .justify_between()
        .gap_1()
        .when(on, |d| d.cursor_text())
        .child(
            div()
                .font_family(MONO_FONT)
                .text_size(px(13.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(if on { TEXT } else { FAINT }))
                .child(text),
        )
        .child(
            div()
                .font_family(MONO_FONT)
                .text_size(px(11.5))
                .text_color(rgb(if on { MUTED } else { FAINT }))
                .child("%"),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.start_editing(f);
            cx.notify();
        }))
}

fn colours_card(app: &Leiifa, cx: &mut Cx) -> Div {
    let loaded = app.draft().is_some();
    let locked = app.light_locked;
    let is_custom = app.draft().is_some_and(|d| d.light.effect == Effect::Custom);
    let info = app.draft().and_then(|d| d.light.effect.info());
    let target = if is_custom { ColorTarget::Paint } else { ColorTarget::Main };
    let enabled = loaded && !locked && (is_custom || info.is_some_and(|i| i.uses_color));
    let can_pick = loaded && !locked && is_custom && !app.selected.is_empty();

    let tid = target as usize;
    let c = app.color_value(target);
    let (h, s, v) = app.color_hsv(target);
    let pure_hue = hsv_to_rgb(h, 1.0, 1.0);
    let sv_bounds = app.color_bounds.clone();
    let hue_bounds = app.color_bounds.clone();
    let white = Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
    let white_clear = Rgba { r: 1.0, g: 1.0, b: 1.0, a: 0.0 };
    let black = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
    let black_clear = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };

    let sv_pad = div()
        .id(("color-sv", tid))
        .relative()
        .w_full()
        .h(px(138.))
        .when(enabled, |d| d.cursor_crosshair())
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded_lg()
                .overflow_hidden()
                .bg(rgb(rgb_hex_u32(pure_hue)))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .bg(linear_gradient(90.0, linear_color_stop(white, 0.0), linear_color_stop(white_clear, 1.0)).color_space(ColorSpace::Srgb)),
                )
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .bg(linear_gradient(180.0, linear_color_stop(black_clear, 0.0), linear_color_stop(black, 1.0)).color_space(ColorSpace::Srgb)),
                ),
        )
        .child(
            canvas(
                move |b, _, _| {
                    sv_bounds.borrow_mut().insert((target, ColorPart::Sv), b);
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full(),
        )
        .child(
            div()
                .absolute()
                .left(relative(s.clamp(0.0, 1.0)))
                .top(relative((1.0 - v).clamp(0.0, 1.0)))
                .ml(px(-7.))
                .mt(px(-7.))
                .size(px(14.))
                .rounded_full()
                .border_2()
                .border_color(rgb(0xffffff))
                .bg(rgb(rgb_hex_u32(c)))
                .shadow_md(),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                if enabled {
                    this.start_color_drag(target, ColorPart::Sv, e.position);
                    cx.notify();
                }
            }),
        );

    let stops = [0xff0000u32, 0xffff00, 0x00ff00, 0x00ffff, 0x0000ff, 0xff00ff, 0xff0000];
    let hue_segments = stops.windows(2).map(|w| {
        div()
            .flex_1()
            .h_full()
            .bg(linear_gradient(90.0, linear_color_stop(rgb(w[0]), 0.0), linear_color_stop(rgb(w[1]), 1.0)).color_space(ColorSpace::Srgb))
    });
    let hue_bar = div()
        .id(("color-hue", tid))
        .relative()
        .flex_1()
        .h(px(20.))
        .flex()
        .items_center()
        .when(enabled, |d| d.cursor_pointer())
        .child(div().w_full().h(px(12.)).rounded_full().overflow_hidden().flex().children(hue_segments))
        .child(
            canvas(
                move |b, _, _| {
                    hue_bounds.borrow_mut().insert((target, ColorPart::Hue), b);
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full(),
        )
        .child(
            div()
                .absolute()
                .left(relative((h / 360.0).clamp(0.0, 1.0)))
                .ml(px(-9.))
                .size(px(18.))
                .rounded_full()
                .bg(rgb(0xffffff))
                .border_2()
                .border_color(rgb(0xffffff))
                .shadow_md(),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                if enabled {
                    this.start_color_drag(target, ColorPart::Hue, e.position);
                    cx.notify();
                }
            }),
        );

    let eyedropper = div()
        .id("eyedropper")
        .size(px(26.))
        .flex_none()
        .rounded_md()
        .flex()
        .items_center()
        .justify_center()
        .when(can_pick, |d| d.cursor_pointer())
        .child(icon(glyph::EYEDROPPER).size(px(18.)).text_color(rgb(if can_pick { TEXT } else { FAINT })))
        .on_click(cx.listener(move |this, _, _, cx| {
            if can_pick {
                this.pick_color_from_selected();
                cx.notify();
            }
        }));
    let eyedropper = fx::hover_bg(eyedropper, "eyedropper", None, PANEL_HI, can_pick);

    let mode_btn = div()
        .id("color-mode")
        .flex()
        .flex_none()
        .items_center()
        .gap_1()
        .h(px(30.))
        .px(px(6.))
        .rounded_md()
        .cursor_pointer()
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(if enabled { TEXT } else { FAINT }))
        .child(if app.color_hex_mode { "HEX" } else { "RGB" })
        .child(icon(glyph::CHEV_DOWN).size(px(14.)).text_color(rgb(MUTED)))
        .on_click(cx.listener(|this, _, _, cx| {
            this.color_hex_mode = !this.color_hex_mode;
            this.hex_editing = None;
            this.rgb_editing = None;
            cx.notify();
        }));
    let mode_btn = fx::hover_bg(mode_btn, "color-mode", None, PANEL_HI, enabled);

    let value_inputs: AnyElement = if app.color_hex_mode {
        let editing = app.hex_editing.as_ref().filter(|(t, _)| *t == target).map(|(_, txt)| txt.clone());
        let hex_text = match &editing {
            Some(t) => format!("{t}|"),
            None => c.to_string(),
        };
        div()
            .id(("hex", tid))
            .flex_1()
            .h(px(30.))
            .px_3()
            .rounded_md()
            .bg(rgb(FIELD))
            .border_1()
            .border_color(rgb(if editing.is_some() { accent() } else { LINE }))
            .flex()
            .items_center()
            .font_family(MONO_FONT)
            .text_size(px(13.))
            .text_color(rgb(if enabled { TEXT } else { FAINT }))
            .when(enabled, |d| d.cursor_text())
            .child(hex_text)
            .on_click(cx.listener(move |this, _, _, cx| {
                if enabled {
                    this.start_hex_editing(target);
                    cx.notify();
                }
            }))
            .into_any_element()
    } else {
        let chan_box = |ch: u8, lbl: &'static str, val: u8| {
            let editing = app.rgb_editing.as_ref().filter(|(t, k, _)| *t == target && *k == ch).map(|(_, _, txt)| txt.clone());
            let txt = match &editing {
                Some(t) => format!("{t}|"),
                None => val.to_string(),
            };
            div()
                .id(("rgb-ch", tid * 4 + ch as usize))
                .flex_1()
                .min_w_0()
                .h(px(30.))
                .px_2()
                .rounded_md()
                .bg(rgb(FIELD))
                .border_1()
                .border_color(rgb(if editing.is_some() { accent() } else { LINE }))
                .flex()
                .items_center()
                .justify_between()
                .text_size(px(12.))
                .when(enabled, |d| d.cursor_text())
                .child(div().text_color(rgb(MUTED)).child(lbl))
                .child(div().font_family(MONO_FONT).text_color(rgb(if enabled { TEXT } else { FAINT })).child(txt))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if enabled {
                        this.start_rgb_editing(target, ch);
                        cx.notify();
                    }
                }))
        };
        div()
            .flex()
            .flex_1()
            .min_w_0()
            .gap(px(6.))
            .child(chan_box(0, "R", c.r))
            .child(chan_box(1, "G", c.g))
            .child(chan_box(2, "B", c.b))
            .into_any_element()
    };

    let swatch_grid = div().flex().flex_col().gap(px(8.)).w_full().children(
        QUICK_SWATCHES.iter().enumerate().map(|(ri, row)| {
            div().flex().items_center().justify_between().w_full().children(row.iter().enumerate().map(|(ci, &sw)| {
                let active = enabled && c == sw;
                let is_black = sw == Rgb::BLACK;
                let idx = ri * 6 + ci;
                div()
                    .id(("swatch", tid * 32 + idx))
                    .size(px(32.))
                    .flex_none()
                    .rounded_full()
                    .bg(rgb(rgb_hex_u32(sw)))
                    .border_2()
                    .border_color(rgb(if active { accent() } else if is_black { 0x45464e } else { 0x000000 }))
                    .when(!active && !is_black, |d| d.border_color(gpui::transparent_black()))
                    .when(enabled, |d| d.cursor_pointer().hover(|s| s.border_color(rgb(TEXT))))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !enabled {
                            return;
                        }
                        this.hex_editing = None;
                        this.rgb_editing = None;
                        match target {
                            ColorTarget::Main => this.set_light_color(sw),
                            ColorTarget::Paint => this.set_paint_color(sw, true),
                        }
                        cx.notify();
                    }))
            }))
        }),
    );

    card()
        .flex_none()
        .flex_basis(px(332.))
        .w(px(332.))
        .min_h(px(0.))
        .p_4()
        .gap(px(10.))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(card_title("Colours", false, true)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .w_full()
                .when(!enabled, |d| d.opacity(0.45))
                .child(sv_pad)
                .child(div().flex().items_center().gap_2().child(eyedropper).child(hue_bar))
                .child(div().flex().items_center().gap_2().child(mode_btn).child(value_inputs))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(div().text_size(px(11.)).font_weight(FontWeight::BOLD).text_color(rgb(MUTED)).child("QUICK COLOURS"))
                        .child(swatch_grid),
                ),
        )
}

fn effects_card(app: &Leiifa, cx: &mut Cx) -> Div {
    let loaded = app.draft().is_some();
    let locked = app.light_locked;
    let enabled = loaded && !locked;
    let cur_effect = app.draft().map(|d| d.light.effect);
    let cur_info = cur_effect.and_then(Effect::info);
    let cur_family = cur_effect.and_then(family_of);
    let uses_b = enabled && cur_info.is_none_or(|i| i.uses_brightness);
    let uses_s = enabled && cur_info.is_some_and(|i| i.uses_speed);
    let bright_pct = app.draft().map_or(0, |d| lighting::brightness_percent(d.light.brightness));
    let warn_bright = uses_b && bright_pct >= BRIGHTNESS_WARN_PERCENT;
    let is_custom = cur_effect == Some(Effect::Custom);
    let is_off = cur_effect == Some(Effect::Off);

    let cur_label = cur_effect.map_or_else(|| "Connect keyboard".to_string(), Effect::plain_name);

    // Single clean context banner.
    let notice: Option<Div> = if warn_bright {
        Some(
            div()
                .flex()
                .items_center()
                .gap_3()
                .w_full()
                .px_4()
                .py(px(10.))
                .rounded_lg()
                .bg(rgb(WARN_BG))
                .border_1()
                .border_color(rgb(WARN_BORDER))
                .child(icon(glyph::WARNING).size(px(16.)).text_color(rgb(WARN)))
                .child(div().flex_1().min_w_0().text_size(px(12.5)).text_color(rgb(TEXT)).child(format!(
                    "Brightness at or above {BRIGHTNESS_WARN_PERCENT}% can cause unstable behaviour such as missed key presses."
                ))),
        )
    } else if loaded && !is_custom && !is_off {
        Some(
            div()
                .flex()
                .items_center()
                .gap_3()
                .w_full()
                .px_4()
                .py(px(10.))
                .rounded_lg()
                .bg(rgb(FIELD))
                .border_1()
                .border_color(rgb(LINE_SUBTLE))
                .child(icon(glyph::INFO).size(px(16.)).text_color(rgb(MUTED)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(12.5))
                        .text_color(rgb(BODY))
                        .child("Global effect active — its colour overrides per-key colours."),
                ),
        )
    } else if loaded && is_custom {
        Some(
            div()
                .flex()
                .items_center()
                .gap_3()
                .w_full()
                .px_4()
                .py(px(10.))
                .rounded_lg()
                .bg(rgb(FIELD))
                .border_1()
                .border_color(rgb(LINE_SUBTLE))
                .child(icon(glyph::INFO).size(px(16.)).text_color(rgb(MUTED)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(12.5))
                        .text_color(rgb(BODY))
                        .child("Select keys above and pick a colour on the left to paint per-key lighting."),
                ),
        )
    } else {
        None
    };

    // 2-column spacious EFFECT SELECTION grid (7 families, matching reference's tile proportions).
    let mut fam_rows = div().flex().flex_col().gap(px(6.)).w_full();
    for chunk in FAMILIES.chunks(2) {
        let mut row = div().flex().gap(px(6.)).w_full();
        for fam in chunk {
            let active = cur_family.is_some_and(|f| f.name == fam.name);
            let first = fam.effects[0];
            let key = format!("fam-{}", fam.name);
            let tile = div()
                .id(("fam", fam.effects[0].id() as usize))
                .flex()
                .items_center()
                .gap_3()
                .flex_1()
                .min_w_0()
                .h(px(34.))
                .px_3()
                .rounded_lg()
                .when(!enabled, |d| d.opacity(0.45))
                .when(enabled, |d| d.cursor_pointer())
                .child(icon(fam.icon).size(px(18.)).text_color(rgb(if active { on_accent() } else { BODY })))
                .child(
                    div()
                        .text_size(px(14.))
                        .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                        .text_color(rgb(if active { on_accent() } else { TEXT }))
                        .whitespace_nowrap()
                        .child(fam.name),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.light_locked && this.draft().is_some() {
                        this.light_menu = None;
                        let already = this.draft().is_some_and(|d| fam.effects.contains(&d.light.effect));
                        if !already {
                            this.set_light_effect(first);
                        }
                        cx.notify();
                    }
                }));
            let tile = if active {
                tile.bg(rgb(accent()))
            } else {
                fx::hover_bg(tile, key, None, PANEL_HI, enabled)
            };
            row = row.child(tile);
        }
        if chunk.len() == 1 {
            row = row.child(div().flex_1().min_w_0());
        }
        fam_rows = fam_rows.child(row);
    }

    // Right column: EFFECT PARAMETERS (variant dropdown + Speed slider only when used).
    let mut params = div()
        .flex()
        .flex_col()
        .gap_4()
        .w_full()
        .flex_1()
        .p_4()
        .rounded_xl()
        .bg(rgb(FIELD))
        .border_1()
        .border_color(rgb(LINE_SUBTLE));

    if let Some(fam) = cur_family {
        let has_variants = fam.effects.len() > 1;
        if has_variants {
            params = params.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .w_full()
                    .child(div().text_size(px(13.)).text_color(rgb(BODY)).child(fam.look_label))
                    .child(dropdown_trigger(app, LightMenu::FamilyLook, cur_label.clone(), PANEL, enabled, cx)),
            );
        }
        if uses_s {
            params = params.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .w_full()
                    .child(div().text_size(px(13.)).text_color(rgb(BODY)).child("Speed"))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(slider(app, Field::LightSpeed, false, 160.0, cx))
                            .child(plain_number_box(app, Field::LightSpeed, PANEL, cx)),
                    ),
            );
        }
        if is_custom {
            let n = app.selected.len();
            params = params
                .child(div().text_size(px(13.)).line_height(px(19.)).text_color(rgb(BODY)).child(if n > 0 {
                    format!("{n} {} selected. Pick a colour on the left to paint them.", if n == 1 { "key" } else { "keys" })
                } else {
                    "Click or drag keys on the keyboard above, then pick a colour on the left.".to_string()
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(button("paint-apply", "Apply current colour", enabled && n > 0).on_click(cx.listener(|this, _, _, cx| {
                            if !this.selected.is_empty() && !this.light_locked {
                                this.paint_selected(this.paint_color);
                                cx.notify();
                            }
                        })))
                        .child(button("paint-off", "Turn off", enabled && n > 0).on_click(cx.listener(|this, _, _, cx| {
                            if !this.selected.is_empty() && !this.light_locked {
                                this.paint_selected(Rgb::BLACK);
                                cx.notify();
                            }
                        }))),
                );
        } else if !has_variants && !uses_s {
            params = params
                .items_center()
                .justify_center()
                .child(div().text_size(px(13.)).text_color(rgb(MUTED)).child("All lights are off."));
        }
    } else {
        params = params
            .items_center()
            .justify_center()
            .child(div().text_size(px(13.)).text_color(rgb(MUTED)).child("Select an effect to configure it."));
    }

    card()
        .min_h(px(0.))
        .p_4()
        .gap_3()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .w_full()
                .child(card_title("Effects", false, true))
                .child(small_text(format!("Current effect: {cur_label}"))),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .child(div().text_size(px(12.)).font_weight(FontWeight::BOLD).text_color(rgb(MUTED)).child("GLOBAL BRIGHTNESS"))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .h(px(36.))
                        .w_full()
                        .when(!uses_b, |d| d.opacity(0.45))
                        .child(slider(app, Field::LightBrightness, false, 200.0, cx))
                        .child(number_box(app, Field::LightBrightness, cx)),
                ),
        )
        .children(notice)
        .child(
            div()
                .flex()
                .gap_4()
                .w_full()
                .flex_1()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .flex_1()
                        .min_w(px(280.))
                        .child(div().text_size(px(12.)).font_weight(FontWeight::BOLD).text_color(rgb(MUTED)).child("EFFECT SELECTION"))
                        .child(div().w_full().flex_1().p_3().rounded_xl().bg(rgb(FIELD)).border_1().border_color(rgb(LINE_SUBTLE)).child(fam_rows)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .flex_1()
                        .min_w(px(230.))
                        .child(div().text_size(px(12.)).font_weight(FontWeight::BOLD).text_color(rgb(MUTED)).child("EFFECT PARAMETERS"))
                        .child(params),
                ),
        )
}

fn lighting_page(app: &Leiifa, cx: &mut Cx) -> impl IntoElement {
    div()
        .flex()
        .gap_4()
        .w_full()
        .child(colours_card(app, cx))
        .child(effects_card(app, cx))
}

// ---------------------------------------------------------------- switch selector

/// Segmented "By model | By type" like the look switch.
fn switch_mode(app: &Leiifa, cx: &mut Cx) -> impl IntoElement {
    div()
        .flex()
        .flex_none()
        .p(px(3.))
        .rounded_md()
        .bg(rgb(FIELD))
        .border_1()
        .border_color(rgb(LINE_SUBTLE))
        .children([("sw-model", "By model", false), ("sw-type", "By type", true)].map(|(id, label, by_type)| {
            let on = app.switch_by_type == by_type;
            div()
                .id(id)
                .px_3()
                .py(px(5.))
                .rounded_sm()
                .text_size(px(13.))
                .cursor_pointer()
                .when(on, |d| d.bg(rgb(accent())).text_color(rgb(on_accent())).font_weight(FontWeight::SEMIBOLD))
                .when(!on, |d| d.text_color(rgb(MUTED)).hover(|s| s.text_color(rgb(TEXT))))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.switch_by_type = by_type;
                    cx.notify();
                }))
                .map(|d| if on { d } else { fx::hover_bg(d, id, None, PANEL_HI, true) })
        }))
}

/// One switch tile (picture, small line, name, travel), like the reference's switch grid.
#[allow(clippy::too_many_arguments)]
fn switch_tile(app: &Leiifa, cx: &mut Cx, n: usize, w: f32, t: u8, top: String, name: &str, note: String) -> impl IntoElement {
    let enabled = !app.selected.is_empty() && app.draft().is_some() && !app.calibrating();
    let active = enabled && app.sel_switch_same() == Some(t);
    div()
        .id(("sw-tile", n))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(2.))
        .w(px(w))
        .px_2()
        .pt_3()
        .pb_3()
        .rounded_lg()
        .border_1()
        .border_color(rgb(if active { accent() } else { LINE }))
        .when(!enabled, |d| d.opacity(0.5))
        .when(enabled, |d| d.cursor_pointer())
        .child(div().pb_1().child(app.art.picture(t, 58.0, 0.0)))
        .child(div().text_size(px(12.)).text_color(rgb(MUTED)).child(top))
        .child(
            div()
                .text_size(px(14.))
                .line_height(px(18.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(TEXT))
                .text_center()
                .child(name.to_string()),
        )
        .child(div().text_size(px(12.)).line_height(px(16.)).text_color(rgb(MUTED)).text_center().child(note))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.set_switch_type(t);
            cx.notify();
        }))
        .map(|d| if active { d.bg(rgb(PANEL_HI)) } else { fx::hover_bg(d, format!("sw-tile{n}"), None, PANEL_HI, enabled) })
}

fn travel_of(t: u8) -> f32 {
    switches::get(t).map_or(3.5, |s| s.travel_max)
}

fn pick_card(app: &Leiifa, cx: &mut Cx) -> Div {
    let sel = !app.selected.is_empty() && app.draft().is_some();
    let tiles: Vec<AnyElement> = if app.switch_by_type {
        switches::writable_types()
            .enumerate()
            .map(|(n, st)| {
                switch_tile(app, cx, n, 120.0, st.id, format!("Type {}", st.id), switches::plain_name(st.id), format!("{:.1} mm", st.travel_max))
                    .into_any_element()
            })
            .collect()
    } else {
        switches::MODELS
            .iter()
            .enumerate()
            .map(|(n, m)| {
                switch_tile(app, cx, 100 + n, 182.0, m.switch_type, format!("Type {} · {:.1} mm", m.switch_type, travel_of(m.switch_type)), m.name, m.note.to_string())
                    .into_any_element()
            })
            .collect()
    };
    card()
        .min_h(px(0.))
        .child(div().flex().items_center().child(card_title("Pick your switch", false, true).child(help(app, cx, Topic::PickSwitch, 0))).child(div().flex_1()).child(switch_mode(app, cx)))
        .child(body_text(
            "The keyboard turns each key's sensor reading into millimetres using its switch type, so the type has to match the switch you fitted. Select the keys you changed, then pick their switch.",
            true,
        ))
        .when(sel, |d| {
            d.child(
                div().child(caps_label("CHANGING SWITCH FOR")).child(
                    div()
                        .text_size(px(15.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(accent()))
                        .child(format!("{} {}", app.selected.len(), if app.selected.len() == 1 { "key" } else { "keys" })),
                ),
            )
        })
        .child(div().flex().flex_wrap().gap_3().pt_1().children(tiles))
        .child(small_text(if app.switch_by_type {
            "Types 3–9 from firmware (types 10 and 11 are excluded due to a stock HE 1.01 firmware bug). Match your switch's total travel."
        } else {
            "Switch not listed? Use By type and match your switch's total travel."
        }))
}

fn calibrate_card(app: &Leiifa, cx: &mut Cx) -> Div {
    let cal_now = app.cal_status.as_ref().map(|st| {
        LAYOUT.iter().filter(|k| st.get(proto::key_index(k.row as usize, k.col as usize)).is_some_and(|&b| b != 0)).count()
    });
    let mut c = card()
        .flex_none()
        .flex_basis(px(360.))
        .w(px(360.))
        .min_h(px(0.))
        .child(card_title("Calibration", false, true).child(help(app, cx, Topic::Calibration, 0)))
        .child(body_text(
            "Teaches the keyboard where each key rests and where it bottoms out. Do it after fitting new switches or changing their type.",
            true,
        ));
    let total = LAYOUT.len();
    c = c.child(
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(div().size(px(8.)).rounded_full().bg(rgb(match cal_now {
                Some(n) if n == total => OK,
                Some(_) => WARN,
                None => FAINT,
            })))
            .child(body_text(&cal_now.map_or("Calibrated now: unknown".into(), |n| format!("Calibrated now: {n} of {total} keys")), true)),
    );

    if let Some(cal) = &app.calib {
        let n = cal.progress.targets.len();
        let left = cal.progress.left();
        let finishing = app.calibrating() && app.busy();
        let can = (cal.preview || app.can_write()) && !finishing;
        let is_preview = cal.preview;
        let names: Vec<String> = left.iter().take(12).map(|&i| madctl::draft::key_name(i)).collect();
        return c
            .child(div().pt_1().child(caps_label("PRESSED ALL THE WAY DOWN")).child(
                div()
                    .text_size(px(22.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(accent()))
                    .child(format!("{} of {n} {}", cal.progress.done(), if n == 1 { "key" } else { "keys" })),
            ))
            .child(small_text(format!("Running for {} s", cal.started.elapsed().as_secs())))
            .when(cal.preview, |d| d.child(info_box("Preview only (started with --preview-calibration): nothing was sent to the keyboard, and Finish and save sends nothing either.")))
            .when(!left.is_empty(), |d| {
                d.child(body_text(
                    &format!("Still to press: {}{}", names.join(", "), if left.len() > names.len() { format!(" +{} more", left.len() - names.len()) } else { String::new() }),
                    true,
                ))
            })
            .child(div().flex_1())
            .child(
                div().flex().child(primary("cal-finish", if finishing { "Saving…" } else { "Finish and save" }, can).on_click(cx.listener(
                    move |this, _, _, cx| {
                        if is_preview || this.can_write() {
                            this.finish_calibration(cx);
                        }
                    },
                ))),
            )
            .child(small_text("Press each key slowly to the bottom, hold about a second, let go; 2 to 3 times. There's no cancel: Finish and save is the way out."))
            .when(!is_preview && !app.can_write(), |d| d.child(info_box("Writes are blocked right now (keyboard not connected or firmware not checked), so Finish and save is off.")));
    }

    let keys = app.cal_keys();
    let partial = !app.selected.is_empty() && keys != crate::all_keys();
    let pending = app.unapplied_switch_keys();
    let ok = app.can_write() && !app.busy() && pending.is_empty() && app.draft().is_some();
    let label = if app.selected.is_empty() {
        "Calibrate all keys".to_string()
    } else {
        format!("Calibrate {} selected {}", keys.len(), if keys.len() == 1 { "key" } else { "keys" })
    };
    c.child(div().flex_1())
        .when(!pending.is_empty(), |d| {
            d.child(info_box("Apply your switch change first: the keyboard measures each key for the switch type it holds now."))
        })
        .child(div().flex().child(button("cal-start", &label, ok).on_click(cx.listener(|this, _, _, cx| {
            if this.can_write() && this.unapplied_switch_keys().is_empty() {
                this.ask_calibrate();
                cx.notify();
            }
        }))))
        .when(partial, |d| {
            d.child(small_text("Stock firmware calibrates the full board in one pass — press unselected keys once before saving."))
        })
        .when(!app.selected.is_empty() && !partial, |d| d.child(small_text("All keys selected: the same as Calibrate all keys.")))
        .when(app.selected.is_empty(), |d| d.child(small_text("Select keys to calibrate only those.")))
}

fn check_card(app: &Leiifa, cx: &mut Cx) -> Div {
    let mut c = card()
        .min_h(px(0.))
        .child(div().flex().items_center().gap_2().child(card_title("Check your switches", false, true).child(help(app, cx, Topic::CheckSwitches, 0))))
        .child(body_text(
            "Press keys all the way down. A key whose sensor swings further than a factory switch usually does gets a ! mark: it may have a longer switch, so check which switch it has. This never picks the type for you, because the readings of different switches overlap.",
            true,
        ));
    let Some(types) = app.types() else {
        return c.child(body_text("Connect the keyboard to check your switches.", false));
    };
    if app.calib.is_some() {
        return c.child(body_text("Paused while calibrating.", false));
    }
    let keys: Vec<usize> = crate::all_keys().into_iter().collect();
    let measured = app.swing.measured(keys.iter().copied(), types);
    let flagged = app.swing.flagged(keys.iter().copied(), types);
    c = c.child(
        div()
            .flex()
            .items_center()
            .gap_3()
            .child(caps_label(&format!("MEASURED {measured} OF {} KEYS", keys.len())))
            .child(div().flex_1())
            .child(button("swing-reset", "Start over", measured > 0).on_click(cx.listener(|this, _, _, cx| {
                this.swing = madctl::switch_check::SwingMeter::new();
                cx.notify();
            }))),
    );
    if flagged.is_empty() {
        c.child(small_text(if measured == 0 {
            "Nothing measured yet. Press a key to the bottom and let it come back up."
        } else {
            "No key reads like a longer switch so far."
        }))
    } else {
        c.child(div().flex().flex_wrap().gap_2().children(flagged.into_iter().map(|(i, swing)| {
            div()
                .flex()
                .items_center()
                .gap_2()
                .px_3()
                .py(px(5.))
                .rounded_md()
                .bg(rgb(PANEL_HI))
                .text_size(px(13.))
                .child(div().size(px(16.)).rounded_full().bg(rgb(WARN)).flex().items_center().justify_center().text_size(px(11.)).font_weight(FontWeight::BOLD).text_color(rgb(on_accent())).child("!"))
                .child(div().font_weight(FontWeight::BOLD).child(madctl::draft::key_name(i)))
                .child(div().text_color(rgb(MUTED)).child(format!("swing {swing} · set as {:.1} mm", travel_of(types[i]))))
        })))
        .child(small_text(format!("Factory switches usually swing about 1100-1300; above {} looks like a longer switch.", switches::LONG_SWING_HINT)))
    }
}

fn switch_page(app: &Leiifa, cx: &mut Cx) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_4()
        .w_full()
        .child(div().flex().gap_4().w_full().child(pick_card(app, cx)).child(calibrate_card(app, cx)))
        .child(check_card(app, cx))
}

#[allow(clippy::too_many_arguments)]
fn feature_switch_row(
    app: &Leiifa,
    cx: &mut Cx,
    id: &'static str,
    title: &'static str,
    desc: &'static str,
    topic: Topic,
    on: bool,
    loaded: bool,
    on_toggle: fn(&mut Leiifa),
) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .p_3()
        .rounded_lg()
        .bg(rgb(FIELD))
        .border_1()
        .border_color(rgb(LINE_SUBTLE))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(TEXT)).child(title))
                        .child(help(app, cx, topic, 0)),
                )
                .child(small_text(desc)),
        )
        .child(
            div()
                .id(id)
                .when(loaded, |d| d.cursor_pointer())
                .child(toggle(Some(on), loaded))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.draft().is_some() {
                        on_toggle(this);
                        cx.notify();
                    }
                })),
        )
}

fn general(app: &Leiifa, cx: &mut Cx) -> impl IntoElement {
    let c = &app.conn;
    let verified = c.connected && !c.unverified();
    let device_name = if c.product.is_empty() { "MAD60 HE V2" } else { &c.product };

    let fw_val = if c.usb_mode == UsbMode::CustomLibhmk {
        let ver = app
            .custom_fw_version
            .as_ref()
            .map(|v| format!("v{v}"))
            .or_else(|| app.libhmk.as_ref().map(|s| format!("v{}.{:02}", s.version >> 8, s.version & 0xFF)))
            .unwrap_or_else(|| "Custom".into());
        format!("Custom {ver}")
    } else if c.usb_mode == UsbMode::DuckBreadIap {
        "Bootloader (IAP)".into()
    } else if c.connected {
        format!("Stock HE {}", c.he_version)
    } else {
        "—".into()
    };

    let conn_val = if c.usb_mode == UsbMode::CustomLibhmk {
        match hmk_rate_label(app) {
            Some(rate) => format!("USB-C · {rate}"),
            None if app.libhmk_fetch_failed => "USB-C · Read failed".into(),
            None => "USB-C · Syncing…".into(),
        }
    } else if c.usb_mode == UsbMode::DuckBreadIap {
        "USB 373B:210D".into()
    } else if c.connected {
        "USB-C · Connected".into()
    } else {
        "Disconnected".into()
    };

    let proto_val = if c.usb_mode == UsbMode::CustomLibhmk {
        "libhmk HID"
    } else if c.usb_mode == UsbMode::DuckBreadIap {
        "Factory IAP Recovery"
    } else if verified {
        "Stock HE 1.01"
    } else if c.connected {
        "Stock HE (Read-only)"
    } else {
        "—"
    };

    let (pill_txt, pill_fg, pill_bg, pill_border, status_note) = if c.usb_mode == UsbMode::CustomLibhmk {
        ("● Connected & Ready", OK, OK_BG, OK_BORDER, "Click Save in the toolbar to write pending changes.")
    } else if c.usb_mode == UsbMode::DuckBreadIap {
        ("● Bootloader Mode", WARN, WARN_BG, WARN_BORDER, "Ready in factory update mode. Choose a firmware slot below to flash.")
    } else if !c.connected {
        ("● Disconnected", BAD, BAD_BG, BAD_BORDER, "Connect over USB-C and close any web driver tab to detect automatically.")
    } else if verified {
        ("● Connected & Ready", OK, OK_BG, OK_BORDER, "Connected in Factory Stock mode. Changes apply with read-back verification.")
    } else {
        ("● Read-Only Mode", WARN, WARN_BG, WARN_BORDER, "Unverified firmware version. Reading works; enable override below to write.")
    };

    let mut fw = card()
        .min_w(px(280.))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(card_title("Keyboard", false, true))
                .child(button("reconnect2", "Reconnect", true).on_click(cx.listener(|this, _, _, cx| this.reconnect(cx)))),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(status_pill(pill_txt, pill_fg, pill_bg, pill_border))
                .child(small_text(status_note)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .w_full()
                .pt_1()
                .child(spec_row("Device", device_name.to_string()))
                .child(spec_row("Firmware", fw_val))
                .child(spec_row("Connection", conn_val))
                .child(spec_row("Protocol", proto_val).border_b_0()),
        );
    if c.unverified() {
        let ov = c.override_unverified;
        fw = fw
            .child(
                div()
                    .id("override")
                    .flex()
                    .items_center()
                    .gap_3()
                    .pt_2()
                    .border_t_1()
                    .border_color(rgb(LINE_SUBTLE))
                    .cursor_pointer()
                    .child(toggle(Some(ov), true))
                    .child(body_text("Allow writes anyway", true))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_override(!ov);
                        cx.notify();
                    })),
            )
            .child(small_text("Enable only if this firmware behaves like HE 1.01. Save a backup first."));
    }

    let loaded = app.draft().is_some();
    let feats = app.draft().map(|d| d.features).unwrap_or_default();
    let switches_card = card()
        .min_h(px(0.))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(card_title("Keyboard switches", false, true).child(help(app, cx, Topic::KeyboardSwitches, 0))),
        )
        .child(body_text(
            "Hardware feature switches stored on the keyboard. Edits stay in your draft until Apply changes.",
            true,
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .child(
                    div()
                        .flex()
                        .gap_3()
                        .w_full()
                        .child(div().flex_1().min_w_0().child(feature_switch_row(
                            app,
                            cx,
                            "ft-nkro",
                            "NKRO (All-key rollover)",
                            "On: unlimited simultaneous keys. Off: 6-key rollover for older BIOS or KVM switches.",
                            Topic::Nkro,
                            feats.nkro,
                            loaded,
                            |this| this.drafts.edit(|d| d.features.nkro = !d.features.nkro),
                        )))
                        .child(div().flex_1().min_w_0().child(feature_switch_row(
                            app,
                            cx,
                            "ft-winlock",
                            "Win Lock",
                            "Disables the Windows key so you can't accidentally tab out of a game (Fn + L-Win).",
                            Topic::WinLock,
                            feats.win_lock,
                            loaded,
                            |this| this.drafts.edit(|d| d.features.win_lock = !d.features.win_lock),
                        ))),
                )
                .child(
                    div()
                        .flex()
                        .gap_3()
                        .w_full()
                        .child(div().flex_1().min_w_0().child(feature_switch_row(
                            app,
                            cx,
                            "ft-mac",
                            "Mac Mode",
                            "Switches base layer to Mac Base (swaps Win/Alt and enables Mac Fn shortcuts; Fn + M).",
                            Topic::MacMode,
                            feats.mac_mode,
                            loaded,
                            |this| this.drafts.edit(|d| d.features.mac_mode = !d.features.mac_mode),
                        )))
                        .child(div().flex_1().min_w_0().child(feature_switch_row(
                            app,
                            cx,
                            "ft-wasd",
                            "WASD / Arrow Swap",
                            "Swaps W, A, S, D with the arrow keys (Fn + R-Shift).",
                            Topic::WasdSwap,
                            feats.wasd_swap,
                            loaded,
                            |this| this.drafts.edit(|d| d.features.wasd_swap = !d.features.wasd_swap),
                        ))),
                ),
        );

    let fw_switcher = firmware_switcher_card(app, cx);
    let is_custom = c.usb_mode == UsbMode::CustomLibhmk;

    let top_row = div()
        .flex()
        .flex_wrap()
        .gap_4()
        .w_full()
        .child(fw)
        .child(
            card()
                .min_w(px(280.))
                .min_h(px(200.))
                .child(card_title("Appearance & Theme", false, true))
                .child(body_text("Customize the keyboard look and accent colour.", true))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(caps_label("KEYBOARD LOOK"))
                        .child(look_switch(app, "gen", cx)),
                )
                .child(caps_label("ACCENT COLOUR"))
                .child({
                    let cur_acc = accent();
                    div().flex().items_center().justify_between().w_full().children(
                        ACCENT_PRESETS.iter().enumerate().map(|(i, &(_name, hex))| {
                            let active = cur_acc == hex;
                            div()
                                .id(("acc-sw", i))
                                .size(px(28.))
                                .flex_none()
                                .rounded_full()
                                .bg(rgb(hex))
                                .border_2()
                                .border_color(if active { rgb(TEXT).into() } else { gpui::transparent_black() })
                                .cursor_pointer()
                                .hover(|s| s.border_color(rgb(TEXT)))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.accent_hex_editing = None;
                                    set_accent(hex);
                                    cx.notify();
                                }))
                        }),
                    )
                })
                .child({
                    let cur_acc = accent();
                    let editing = app.accent_hex_editing.clone();
                    let hex_txt = match &editing {
                        Some(t) => format!("{t}|"),
                        None => format!("#{cur_acc:06X}"),
                    };
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(div().size(px(22.)).flex_none().rounded_md().bg(rgb(cur_acc)).border_1().border_color(rgb(LINE)))
                        .child(
                            div()
                                .id("acc-hex-input")
                                .flex_1()
                                .h(px(30.))
                                .px_3()
                                .rounded_md()
                                .bg(rgb(FIELD))
                                .border_1()
                                .border_color(rgb(if editing.is_some() { accent() } else { LINE }))
                                .flex()
                                .items_center()
                                .font_family(MONO_FONT)
                                .text_size(px(12.))
                                .text_color(rgb(TEXT))
                                .cursor_text()
                                .child(hex_txt)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.accent_hex_editing = Some(format!("#{cur_acc:06X}"));
                                    cx.notify();
                                })),
                        )
                        .child(button("acc-reset", "Default", cur_acc != DEFAULT_ACCENT).on_click(cx.listener(|this, _, _, cx| {
                            this.accent_hex_editing = None;
                            set_accent(DEFAULT_ACCENT);
                            cx.notify();
                        })))
                }),
        );

    if is_custom {
        return div()
            .flex()
            .flex_col()
            .gap_4()
            .w_full()
            .child(top_row)
            .child(profile_names_card(app, cx))
            .child(libhmk_control_card(app, cx))
            .child(fw_switcher);
    }

    div()
        .flex()
        .flex_col()
        .gap_4()
        .w_full()
        .child(top_row)
        .child(fw_switcher)
        .child(switches_card)
}

fn profile_names_card(app: &Leiifa, cx: &mut Cx) -> Div {
    let active_p = app.libhmk.as_ref().map(|s| s.profile as usize).unwrap_or(0).min(3);
    let mut rows = div().flex().flex_col().gap_2().w_full();
    for p in 0..4usize {
        let glow = crate::libhmk_ui::profile_glow_color(p);
        let is_active = p == active_p;
        let editing = app.profile_editing.as_ref().filter(|(idx, _)| *idx == p).map(|(_, t)| t.clone());
        let cur_ic = app.profile_meta[p].icon_idx % PROFILE_ICONS.len();
        let name_el: AnyElement = if let Some(draft) = editing {
            div()
                .id(("gen-prof-in", p))
                .w(px(176.))
                .h(px(30.))
                .px_2()
                .rounded_md()
                .bg(rgb(PANEL))
                .border_1()
                .border_color(rgb(accent()))
                .flex()
                .items_center()
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(TEXT))
                .child(format!("{draft}|"))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .into_any_element()
        } else {
            div()
                .id(("gen-prof-lbl", p))
                .w(px(176.))
                .h(px(30.))
                .px_2()
                .rounded_md()
                .bg(rgb(PANEL))
                .border_1()
                .border_color(rgb(LINE))
                .flex()
                .items_center()
                .justify_between()
                .cursor_text()
                .hover(|s| s.border_color(rgb(accent())))
                .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(TEXT)).child(app.profile_name(p).to_string()))
                .child(div().text_size(px(10.5)).text_color(rgb(MUTED)).child("Edit"))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.start_profile_rename(p);
                    cx.notify();
                }))
                .into_any_element()
        };

        let icon_picks = div().flex().items_center().gap_1().children(PROFILE_ICONS.iter().enumerate().map(|(i, &(_lbl, g))| {
            let on = cur_ic == i;
            div()
                .id(("gen-prof-ic", p * 16 + i))
                .size(px(28.))
                .rounded_md()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .bg(rgb(if on { accent() } else { PANEL }))
                .border_1()
                .border_color(rgb(if on { accent() } else { LINE }))
                .child(icon(g).size(px(14.)).text_color(rgb(if on { on_accent() } else { BODY })))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_profile_icon(p, i);
                    cx.notify();
                }))
        }));

        rows = rows.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .px_3()
                .py_2()
                .rounded_lg()
                .bg(rgb(FIELD))
                .border_1()
                .border_color(rgb(if is_active { glow } else { LINE }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().size(px(9.)).flex_none().rounded_full().bg(rgb(glow)))
                        .child(
                            div()
                                .w(px(28.))
                                .text_size(px(13.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(if is_active { TEXT } else { BODY }))
                                .child(format!("P{}", p + 1)),
                        )
                        .child(name_el),
                )
                .child(icon_picks),
        );
    }

    div()
        .flex()
        .flex_col()
        .gap_3()
        .w_full()
        .p_5()
        .rounded_xl()
        .bg(rgb(PANEL))
        .border_1()
        .border_color(rgb(LINE))
        .child(card_title("Profile Names & Icons", false, true).child(help(app, cx, Topic::CustomProfiles, 3)))
        .child(body_text("Give each onboard profile a friendly name and icon. Saved locally on this PC.", true))
        .child(rows)
}

fn resolve_doc_path(rel: &str) -> Option<std::path::PathBuf> {
    let direct = std::path::PathBuf::from(rel);
    if direct.exists() {
        return Some(direct);
    }
    if let Ok(exe) = std::env::current_exe() {
        for anc in exe.ancestors().skip(1).take(4) {
            let candidate = anc.join(rel);
            if candidate.exists() {
                return Some(candidate);
            }
        }
    }
    None
}

fn kbd_pill(key: &str) -> Div {
    div()
        .px(px(7.))
        .py(px(2.))
        .rounded_md()
        .bg(rgb(FIELD))
        .border_1()
        .border_color(rgb(LINE))
        .font_family(MONO_FONT)
        .text_size(px(11.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(TEXT))
        .whitespace_nowrap()
        .child(key.to_string())
}

fn shortcut_row(action: &str, keys: &[&'static str], last: bool) -> Div {
    let mut pills = div().flex().flex_none().items_center().gap(px(4.));
    for &tok in keys {
        if tok == "+" || tok == "/" {
            pills = pills.child(div().text_size(px(10.5)).text_color(rgb(FAINT)).child(tok));
        } else {
            pills = pills.child(kbd_pill(tok));
        }
    }
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .py(px(7.))
        .when(!last, |d| d.border_b_1().border_color(rgb(LINE_SUBTLE)))
        .child(div().text_size(px(12.5)).text_color(rgb(BODY)).child(action.to_string()))
        .child(pills)
}

fn about(app: &Leiifa, cx: &mut Cx) -> impl IntoElement {
    let _ = APP_DESCRIPTION;
    let c = &app.conn;
    let is_custom = c.usb_mode == UsbMode::CustomLibhmk;
    let is_iap = c.usb_mode == UsbMode::DuckBreadIap;
    let is_1k = is_custom && app.libhmk.as_ref().is_some_and(|s| !s.options.high_polling_rate_enabled);

    let (mode_txt, mode_fg, mode_bg, mode_border) = if is_custom {
        if is_1k {
            ("● Custom 1 kHz", OK, OK_BG, OK_BORDER)
        } else {
            ("● Custom 8 kHz", OK, OK_BG, OK_BORDER)
        }
    } else if is_iap {
        ("● Bootloader", WARN, WARN_BG, WARN_BORDER)
    } else if c.connected {
        ("● Factory Stock", OK, OK_BG, OK_BORDER)
    } else {
        ("● Offline", MUTED, FIELD, LINE)
    };

    let scan_polling = if is_custom {
        if is_1k {
            "8,237 Hz Hall · 1 kHz USB"
        } else {
            "8,237 Hz Hall · 8 kHz USB HS"
        }
    } else if c.connected {
        "4 kHz Hall · 8 kHz USB"
    } else {
        "Up to 8,237 Hz Hall · 8 kHz USB"
    };

    let fw_version = if is_custom {
        app.custom_fw_version
            .as_ref()
            .map(|v| format!("Custom v{v}"))
            .or_else(|| app.libhmk.as_ref().map(|s| format!("Custom v{}.{:02}", s.version >> 8, s.version & 0xFF)))
            .unwrap_or_else(|| "Custom (libhmk)".into())
    } else if is_iap {
        "Bootloader (IAP)".into()
    } else if c.connected {
        format!("Stock HE {}", c.he_version)
    } else {
        "Not connected".into()
    };

    let profiles_label = if is_custom { "4 onboard" } else { "1 onboard" };

    // 1. Product Hero Card
    let hero_card = card()
        .flex_none()
        .flex_basis(Length::Auto)
        .w_full()
        .p_5()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_4()
                .w_full()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_4()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .size(px(50.))
                                .flex_none()
                                .rounded_xl()
                                .bg(rgb(FIELD))
                                .border_1()
                                .border_color(rgb(LINE))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(icon(glyph::LEIIFA_MARK).size(px(28.)).text_color(rgb(accent()))),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(4.))
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            div()
                                                .text_size(px(20.))
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(rgb(TEXT))
                                                .whitespace_nowrap()
                                                .child(APP_NAME),
                                        )
                                        .child(
                                            div()
                                                .flex_none()
                                                .px_2()
                                                .py(px(2.))
                                                .rounded_full()
                                                .bg(rgb(FIELD))
                                                .border_1()
                                                .border_color(rgb(LINE))
                                                .font_family(MONO_FONT)
                                                .text_size(px(11.))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(rgb(BODY))
                                                .whitespace_nowrap()
                                                .child(format!("v{APP_VERSION}")),
                                        )
                                        .child(status_pill(mode_txt, mode_fg, mode_bg, mode_border)),
                                )
                                .child(
                                    div()
                                        .text_size(px(13.))
                                        .text_color(rgb(MUTED))
                                        .child("Native Hall-Effect Keyboard Studio for MAD60 HE V2"),
                                ),
                        ),
                )
                .child(status_pill("Local · Offline", MUTED, FIELD, LINE)),
        );

    // 2. System & Hardware Spec Grid (2-column clean key-value cards)
    let specs_grid = div()
        .flex()
        .flex_none()
        .gap_4()
        .w_full()
        .child(
            card()
                .flex_1()
                .min_w_0()
                .gap_2()
                .child(card_title("Hardware", false, true))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .w_full()
                        .child(spec_row("Hardware", "MADLIONS MAD60 HE V2"))
                        .child(spec_row("MCU", "Artery AT32F405RCT7"))
                        .child(spec_row("Scan / Polling", scan_polling).border_b_0()),
                ),
        )
        .child(
            card()
                .flex_1()
                .min_w_0()
                .gap_2()
                .child(card_title("System", false, true))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .w_full()
                        .child(spec_row("Firmware Version", fw_version))
                        .child(spec_row("Profiles", profiles_label))
                        .child(spec_row("Local Storage", r"%APPDATA%\Leiifa60-HE").border_b_0()),
                ),
        );

    // 3. Keyboard Shortcuts Card (compact 2-column grid with monochrome keycap pills)
    let shortcuts_left: &[(&str, &[&str])] = &[
        ("Switch keyboard page", &["Alt", "+", "1..6"]),
        ("Undo / redo edit", &["Ctrl", "+", "Z", "/", "Y"]),
        ("Save to keyboard", &["Ctrl", "+", "S"]),
        ("Select all keys", &["Ctrl", "+", "A"]),
    ];
    let shortcuts_right: &[(&str, &[&str])] = &[
        ("Close popup / deselect", &["Esc"]),
        ("Reset key binding", &["Right-click"]),
        ("Step actuation / RT", &["[", "/", "]"]),
        ("Cycle focus region", &["Tab"]),
    ];
    let shortcuts_card = card()
        .flex_none()
        .flex_basis(Length::Auto)
        .w_full()
        .gap_3()
        .child(card_title("Keyboard Shortcuts", false, true))
        .child(
            div()
                .flex()
                .gap_6()
                .w_full()
                .child(
                    div().flex().flex_col().flex_1().min_w_0().children(
                        shortcuts_left
                            .iter()
                            .enumerate()
                            .map(|(i, &(act, keys))| shortcut_row(act, keys, i + 1 == shortcuts_left.len())),
                    ),
                )
                .child(
                    div().flex().flex_col().flex_1().min_w_0().children(
                        shortcuts_right
                            .iter()
                            .enumerate()
                            .map(|(i, &(act, keys))| shortcut_row(act, keys, i + 1 == shortcuts_right.len())),
                    ),
                ),
        );

    // 4. Quick Reference & Local Docs Card (compact clickable tiles — zero prose wall)
    let guide_meta: [(&'static str, Page); 6] = [
        (glyph::RAPID, Page::Quick),
        (glyph::SWITCH, Page::Switch),
        (glyph::LIGHT, Page::Lighting),
        (glyph::REMAP, Page::Remap),
        (glyph::ADVANCED, Page::Advanced),
        (glyph::BACKUP, Page::Backups),
    ];
    let mut ref_rows = div().flex().flex_col().gap_2().w_full();
    for (row_idx, chunk) in GUIDES.chunks(3).enumerate() {
        let mut row = div().flex().gap_2().w_full();
        for (col_idx, g) in chunk.iter().enumerate() {
            let idx = row_idx * 3 + col_idx;
            let _ = g.bullets;
            let (ic, target_page) = guide_meta.get(idx).copied().unwrap_or((glyph::INFO, Page::Quick));
            let tile = div()
                .id(("about-ref", idx))
                .flex()
                .flex_col()
                .gap(px(4.))
                .flex_1()
                .min_w_0()
                .p_3()
                .rounded_lg()
                .border_1()
                .border_color(rgb(LINE_SUBTLE))
                .cursor_pointer()
                .hover(|s| s.border_color(rgb(LINE)))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .min_w_0()
                                .child(icon(ic).size(px(14.)).text_color(rgb(accent())))
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(TEXT))
                                        .child(g.title),
                                ),
                        )
                        .child(div().flex_none().text_size(px(11.5)).text_color(rgb(FAINT)).child("→")),
                )
                .child(div().text_size(px(11.5)).line_height(px(16.)).text_color(rgb(MUTED)).child(g.summary))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_page(target_page);
                    cx.notify();
                }));
            row = row.child(fx::hover_bg(tile, format!("about-ref-{idx}"), Some(FIELD), PANEL_HI, true));
        }
        ref_rows = ref_rows.child(row);
    }

    let docs = [
        ("Performance", "docs/performance.md"),
        ("Lighting", "docs/lighting.md"),
        ("Keymap & Macros", "docs/keymap-and-macros.md"),
        ("Advanced Keys", "docs/advanced-keys-and-other.md"),
        ("Firmware Map", "docs/firmware-map.md"),
    ];
    let doc_pills = div().flex().items_center().gap_2().w_full().children(docs.iter().enumerate().map(|(i, &(title, path))| {
        let pill = div()
            .id(("doc-open", i))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .px_3()
            .py(px(6.))
            .rounded_md()
            .border_1()
            .border_color(rgb(LINE_SUBTLE))
            .cursor_pointer()
            .hover(|s| s.border_color(rgb(LINE)))
            .child(icon(glyph::DOC).size(px(13.)).text_color(rgb(MUTED)))
            .child(div().text_size(px(12.)).font_weight(FontWeight::MEDIUM).text_color(rgb(BODY)).whitespace_nowrap().child(title))
            .child(div().text_size(px(11.)).text_color(rgb(FAINT)).child("↗"))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(full) = resolve_doc_path(path) {
                    if let Err(e) = std::process::Command::new("cmd").args(["/C", "start", ""]).arg(&full).spawn() {
                        this.toast(true, "Could not open document", vec![format!("{e}")], cx);
                    }
                } else {
                    this.toast(
                        true,
                        "Document not found",
                        vec![format!("Could not find {path} next to the app or in the workspace.")],
                        cx,
                    );
                }
                cx.notify();
            }));
        fx::hover_bg(pill, format!("doc-open-{i}"), Some(FIELD), PANEL_HI, true)
    }));

    let quick_ref_card = card()
        .flex_none()
        .flex_basis(Length::Auto)
        .w_full()
        .gap_3()
        .child(card_title("Quick Reference", false, true))
        .child(ref_rows)
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .pt_2()
                .border_t_1()
                .border_color(rgb(LINE_SUBTLE))
                .child(caps_label("LOCAL DOCUMENTATION"))
                .child(doc_pills),
        );

    div()
        .flex()
        .flex_col()
        .gap_4()
        .w_full()
        .child(hero_card)
        .child(specs_grid)
        .child(shortcuts_card)
        .child(quick_ref_card)
}

// ---------------------------------------------------------------- toasts + dialog

fn toasts(app: &Leiifa, cx: &mut Cx) -> impl IntoElement {
    div()
        .absolute()
        .right(px(16.))
        .bottom(px(16.))
        .flex()
        .flex_col()
        .gap_2()
        .w(px(320.))
        .children(app.toasts.iter().map(|t| {
            let id = t.id;
            div()
                .relative()
                .flex()
                .gap_3()
                .p_3()
                .rounded_lg()
                .bg(rgb(PANEL_HI))
                .border_1()
                .border_color(rgb(LINE))
                .shadow_lg()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .gap_1()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(div().size(px(8.)).flex_none().rounded_full().bg(rgb(if t.error { BAD } else { OK })))
                                .child(div().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).child(t.title.clone())),
                        )
                        .children(t.lines.iter().map(|l| small_text(l.clone()))),
                )
                .child(
                    div()
                        .id(("toast-x", id as usize))
                        .cursor_pointer()
                        .child(icon(glyph::CLOSE).size(px(14.)).text_color(rgb(MUTED)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.close_toast(id);
                            cx.notify();
                        })),
                )
                .with_animation(("toast", id as usize), fx::anim(fx::MOVE_MS), |d, t| d.opacity(t).top(px(lerp(10.0, 0.0, t))))
        }))
}

/// The dark backdrop and box every dialog uses. Clicking outside closes it.
fn dialog_shell(cx: &mut Cx, w: f32) -> (Stateful<Div>, Stateful<Div>) {
    let bg = div()
        .id("dialog-bg")
        .absolute()
        .inset_0()
        .bg(rgba(0x000000aa))
        .flex()
        .items_center()
        .justify_center()
        .occlude()
        .on_click(cx.listener(|this, _, _, cx| {
            this.dialog = None;
            this.fw_confirm = None;
            cx.notify();
        }));
    let body = div()
        .id("dialog")
        .flex()
        .flex_col()
        .gap_3()
        .w(px(w))
        .p_6()
        .rounded_xl()
        .bg(rgb(PANEL))
        .border_1()
        .border_color(rgb(LINE))
        .on_click(|_, _, cx| cx.stop_propagation());
    (bg, body)
}

fn calibrate_dialog(app: &Leiifa, cx: &mut Cx) -> Stateful<Div> {
    let n = app.cal_targets.len();
    let partial = n != crate::all_keys().len();
    let blocked = !app.can_write();
    let (bg, body) = dialog_shell(cx, 600.0);
    let step = |num: &str, text: &str| {
        div()
            .flex()
            .items_start()
            .gap_3()
            .child(div().size(px(22.)).flex_none().rounded_full().bg(rgb(PANEL_HI)).flex().items_center().justify_center().text_size(px(12.)).font_weight(FontWeight::BOLD).child(num.to_string()))
            .child(div().flex_1().min_w_0().text_size(px(14.)).line_height(px(20.)).text_color(rgb(BODY)).child(text.to_string()))
    };
    bg.child(
        body.child(card_title(&if partial { format!("Calibrate {n} {}?", if n == 1 { "key" } else { "keys" }) } else { "Calibrate all keys?".to_string() }, false, true))
            .child(body_text("Calibration teaches the keyboard where each key rests and where it bottoms out.", false))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .py_1()
                    .child(step("1", "Press Start. The keys to calibrate turn amber on the keyboard picture."))
                    .child(step("2", "Press each amber key slowly all the way down, hold it about a second, let go. Do it 2 to 3 times per key. It turns green once it went past 0.5 mm."))
                    .child(step("3", "Press Finish and save. The keyboard stores what it measured, and this window reads back which keys are calibrated.")),
            )
            .child(info_box("There's no cancel: once it starts, Finish and save is the only way out (it saves what was measured)."))
            .when(partial, |d| {
                d.child(info_box(
                    "Stock firmware calibrates the full board in one pass while tracking your selected keys. Give any unselected keys one full press before saving.",
                ))
            })
            .when(blocked, |d| {
                d.child(info_box(if !app.conn.connected {
                    "The keyboard isn't connected, so calibration can't start."
                } else {
                    "This firmware hasn't been checked with this app. Allow writes in General Settings first."
                }))
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .pt_2()
                    .child(div().flex_1())
                    .child(button("c-cancel", "Not now", true).on_click(cx.listener(|this, _, _, cx| {
                        this.dialog = None;
                        cx.notify();
                    })))
                    .child(primary("c-start", "Start calibration", !blocked && !app.busy()).on_click(cx.listener(move |this, _, _, cx| {
                        if !blocked && !this.busy() {
                            this.start_calibration(cx);
                        }
                    }))),
            ),
    )
}

fn review_dialog(app: &Leiifa, cx: &mut Cx) -> Stateful<Div> {
    let changes = app.drafts.changes();
    let areas = app.drafts.dirty_areas();
    let c = &app.conn;
    let blocked = !c.connected || (c.unverified() && !c.override_unverified);
    let lines = changes.iter().map(|ch| {
        div()
            .flex()
            .items_start()
            .gap_2()
            .child(div().pt(px(6.)).child(div().size(px(6.)).rounded_full().bg(rgb(accent()))))
            .child(div().text_size(px(14.)).line_height(px(20.)).child(ch.text.clone()))
    });
    let (bg, body) = dialog_shell(cx, 620.0);
    bg.child(
        body.child(card_title("Apply these changes?", false, true))
            .child(body_text(
                "The app reads the keyboard first, writes only these values, then reads them back and shows what the keyboard stored.",
                false,
            ))
            .child(div().id("review-list").flex().flex_col().gap_2().py_2().max_h(px(300.)).overflow_y_scroll().children(lines))
            .when(areas.contains(&madctl::draft::Area::SwitchType), |d| {
                d.child(info_box("After Apply, calibrate the keys whose switch changed: Switch Selector → Calibrate."))
            })
            .when(
                areas.contains(&madctl::draft::Area::CustomColors)
                    && app.draft().is_some_and(|dr| dr.light.effect != Effect::Custom),
                |d| {
                    d.child(info_box(
                        "Your effect is not set to Custom yet. These per-key colours will be saved to the keyboard, and will show once you switch the effect to Custom.",
                    ))
                },
            )
            .when(blocked, |d| {
                d.child(info_box(if !c.connected {
                    "The keyboard isn't connected, so nothing can be written now."
                } else {
                    "This firmware hasn't been checked with this app. Allow writes in General Settings first."
                }))
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .pt_2()
                    .child(button("d-revert", "Revert all", true).on_click(cx.listener(|this, _, _, cx| {
                        this.revert();
                        this.dialog = None;
                        cx.notify();
                    })))
                    .child(div().flex_1())
                    .child(button("d-cancel", "Keep editing", true).on_click(cx.listener(|this, _, _, cx| {
                        this.dialog = None;
                        cx.notify();
                    })))
                    .child(primary("d-apply", "Write to keyboard", !blocked && !app.busy()).on_click(cx.listener(move |this, _, _, cx| {
                        if !blocked && !this.busy() {
                            this.apply(cx);
                        }
                    }))),
            ),
    )
}

fn custom_review_dialog(app: &Leiifa, cx: &mut Cx) -> Stateful<Div> {
    let summary = app.libhmk_change_summary();
    let locked = app.busy() || app.calibrating();
    let connected = app.conn.usb_mode == UsbMode::CustomLibhmk;
    let can_save = connected && !locked && app.libhmk_change_count() > 0;
    let lines: Vec<AnyElement> = if summary.is_empty() {
        vec![small_text("No unsaved changes.").into_any_element()]
    } else {
        summary
            .into_iter()
            .map(|text| {
                div()
                    .flex()
                    .items_start()
                    .gap_2()
                    .child(div().pt(px(6.)).child(div().size(px(6.)).rounded_full().bg(rgb(accent()))))
                    .child(div().text_size(px(14.)).line_height(px(20.)).child(text))
                    .into_any_element()
            })
            .collect()
    };
    let (bg, body) = dialog_shell(cx, 580.0);
    bg.child(
        body.child(card_title("Save changes to keyboard?", false, true))
            .child(body_text(
                "Only the modified sections of your active Custom profile are written to the keyboard and read back to confirm.",
                false,
            ))
            .child(div().id("custom-review-list").flex().flex_col().gap_2().py_2().max_h(px(300.)).overflow_y_scroll().children(lines))
            .when(!connected, |d| {
                d.child(info_box("The keyboard is not connected in Custom mode, so changes cannot be saved right now."))
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .pt_2()
                    .child(button("cd-revert", "Revert all", !locked).on_click(cx.listener(|this, _, _, cx| {
                        if !this.busy() && !this.calibrating() {
                            this.libhmk_revert();
                            this.dialog = None;
                            cx.notify();
                        }
                    })))
                    .child(div().flex_1())
                    .child(button("cd-cancel", "Keep editing", true).on_click(cx.listener(|this, _, _, cx| {
                        this.dialog = None;
                        cx.notify();
                    })))
                    .child(
                        primary("cd-save", if app.libhmk_saving() { "Saving…" } else { "Save to keyboard" }, can_save).on_click(cx.listener(
                            move |this, _, _, cx| {
                                if can_save && !this.busy() && !this.calibrating() {
                                    this.dialog = None;
                                    this.libhmk_save(cx);
                                    cx.notify();
                                }
                            },
                        )),
                    ),
            ),
    )
}

// ---------------------------------------------------------------- Stage 5: Safe 3-Way Firmware Switcher + libhmk RGB/Tachyon

fn firmware_switcher_card(app: &Leiifa, cx: &mut Cx) -> Div {
    let mode = app.conn.usb_mode;
    let busy = app.busy() || app.calibrating();
    let stock_found = app.fw_slot_paths[0].is_some();
    let custom_found = app.fw_slot_paths[1].is_some();
    let default_cfg_saved = madctl::iap::app_default_stock_backup_path().is_file();
    let flashable_mode = matches!(mode, UsbMode::StockHe101 | UsbMode::CustomLibhmk | UsbMode::DuckBreadIap);
    let on_stock = mode == UsbMode::StockHe101;
    let on_custom = mode == UsbMode::CustomLibhmk;
    let can_switch_stock = !busy && stock_found && flashable_mode && !on_stock;
    let can_switch_custom = !busy && custom_found && flashable_mode;
    let fw_help = help(app, cx, Topic::FirmwareUpdater, 0);

    let stock_pill = if on_stock {
        status_pill("ACTIVE", OK, OK_BG, OK_BORDER)
    } else if stock_found {
        status_pill("SAVED IN APP", OK, OK_BG, OK_BORDER)
    } else {
        status_pill("NOT IMPORTED", WARN, WARN_BG, WARN_BORDER)
    };

    let stock_actions = if !stock_found {
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(
                primary("fw-stock-import", "Import Stock .bin…", !busy).on_click(cx.listener(|this, _, _, cx| {
                    this.import_stock_firmware(cx);
                })),
            )
            .when(on_stock, |d| {
                d.child(
                    button("fw-stock-save-cfg", "Save Default Config", !busy).on_click(cx.listener(|this, _, _, cx| {
                        this.save_stock_default_config(cx);
                    })),
                )
            })
    } else {
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(
                primary("fw-stock", if on_stock { "Running now" } else { "Switch to Stock" }, can_switch_stock)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if can_switch_stock {
                            this.ask_flash_firmware(FirmwareSlot::StockHe101, cx);
                        }
                    })),
            )
            .when(on_stock, |d| {
                d.child(
                    button("fw-stock-save-cfg", "Save Default Config", !busy).on_click(cx.listener(|this, _, _, cx| {
                        this.save_stock_default_config(cx);
                    })),
                )
            })
            .child(
                button("fw-stock-replace", "Replace .bin…", !busy).on_click(cx.listener(|this, _, _, cx| {
                    this.import_stock_firmware(cx);
                })),
            )
    };

    let stock_card = div()
        .flex_1()
        .min_w(px(280.))
        .flex()
        .flex_col()
        .gap_2()
        .p_4()
        .rounded_lg()
        .bg(rgb(if on_stock { PANEL_HI } else { FIELD }))
        .border_1()
        .border_color(rgb(if on_stock { accent() } else { LINE_SUBTLE }))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(div().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(TEXT)).child("Factory Stock (HE 1.01)"))
                .child(stock_pill),
        )
        .child(small_text(
            "Bring your own official MAD60 HE V2 stock .bin (not bundled). Your default Stock settings are saved locally in the app and auto-restored when switching back.",
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .pt_1()
                .child(spec_row("Stock Image", if stock_found { "Verified & stored in app" } else { "Import .bin to enable" }))
                .child(spec_row("Default Config", if default_cfg_saved { "Saved in app" } else { "Auto-saved before flash" })),
        )
        .child(div().flex_1())
        .child(div().pt_2().child(stock_actions));

    let custom_card = div()
        .flex_1()
        .min_w(px(280.))
        .flex()
        .flex_col()
        .gap_2()
        .p_4()
        .rounded_lg()
        .bg(rgb(if on_custom { PANEL_HI } else { FIELD }))
        .border_1()
        .border_color(rgb(if on_custom { accent() } else { LINE_SUBTLE }))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(div().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(TEXT)).child("Custom libhmk (8 kHz)"))
                .child(if on_custom {
                    status_pill("ACTIVE", OK, OK_BG, OK_BORDER)
                } else {
                    status_pill("OPEN-SOURCE", MUTED, PANEL, LINE)
                }),
        )
        .child(small_text(
            "True ~8.2 kHz Hall scan, zero deadband, 4 onboard profiles, Continuous RT, Layered RGB + Live RT Glow, Real Tachyon Mode, and Analog Gamepad.",
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .pt_1()
                .child(spec_row("Hall Scan Rate", "~8,237 Hz · Zero deadband"))
                .child(spec_row("Recovery", "Page-0 CRC32 · Bootloader safe")),
        )
        .child(div().flex_1())
        .child(
            div().pt_2().flex().items_center().gap_2().child(
                primary(
                    "fw-custom",
                    if on_custom { "Update / Reflash Custom" } else { "Switch to Custom" },
                    can_switch_custom,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if can_switch_custom {
                        this.ask_flash_firmware(FirmwareSlot::CustomLibhmk, cx);
                    }
                })),
            ),
        );

    div()
        .flex()
        .flex_col()
        .gap_3()
        .w_full()
        .p_5()
        .rounded_xl()
        .bg(rgb(PANEL))
        .border_1()
        .border_color(rgb(LINE))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(card_title("Firmware", false, true).child(fw_help))
                .child(small_text(format!("USB mode: {}", mode.label()))),
        )
        .child(body_text(
            "Switch safely over USB-C without touching the 32 KB factory recovery bootloader. Your default Stock settings are saved locally in the app before flashing.",
            true,
        ))
        .when_some(app.fw_progress_text(), |d, msg| d.child(info_box(&msg)))
        .child(div().flex().flex_wrap().gap_3().w_full().child(stock_card).child(custom_card))
}

fn libhmk_control_card(app: &Leiifa, cx: &mut Cx) -> Div {
    let busy = app.busy();
    let Some(st) = &app.libhmk else {
        return div()
            .flex()
            .flex_col()
            .gap_3()
            .w_full()
            .p_5()
            .rounded_xl()
            .bg(rgb(PANEL))
            .border_1()
            .border_color(rgb(LINE))
            .child(card_title("Polling Rate", false, true).child(help(app, cx, Topic::PollingRate, 0)))
            .child(body_text("Reading keyboard settings…", true));
    };
    let opts = st.options;

    let radio_row = |id: &'static str, label: &'static str, selected: bool, high: bool, cx: &mut Cx| {
        div()
            .id(id)
            .flex()
            .items_center()
            .gap_3()
            .w_full()
            .px_4()
            .py(px(10.))
            .rounded_lg()
            .when(!busy, |d| d.cursor_pointer())
            .bg(rgb(if selected { PANEL_HI } else { FIELD }))
            .border_1()
            .border_color(rgb(if selected { accent() } else { LINE }))
            .child(
                div()
                    .size(px(16.))
                    .flex_none()
                    .rounded_full()
                    .border_2()
                    .border_color(rgb(if selected { accent() } else { MUTED }))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(selected, |d| d.child(div().size(px(8.)).rounded_full().bg(rgb(accent())))),
            )
            .child(
                div()
                    .font_family(MONO_FONT)
                    .text_size(px(14.))
                    .font_weight(if selected { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                    .text_color(rgb(if selected { TEXT } else { BODY }))
                    .child(label),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.busy() && opts.high_polling_rate_enabled != high {
                    let mut next = opts;
                    next.high_polling_rate_enabled = high;
                    this.libhmk_update_options(next, cx);
                }
            }))
    };

    div()
        .flex()
        .flex_col()
        .gap_4()
        .w_full()
        .p_5()
        .rounded_xl()
        .bg(rgb(PANEL))
        .border_1()
        .border_color(rgb(LINE))
        .child(card_title("Polling Rate", false, true).child(help(app, cx, Topic::PollingRate, 0)))
        .child(body_text(
            "Determines how often the keyboard reports to your PC. Higher polling rates reduce latency.",
            true,
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .child(radio_row("hmk-pr-8k", "8000 Hz", opts.high_polling_rate_enabled, true, cx))
                .child(radio_row("hmk-pr-1k", "1000 Hz", !opts.high_polling_rate_enabled, false, cx)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .pt_1()
                .child(button("hmk-reboot", "Reboot Keyboard", !busy).on_click(cx.listener(|this, _, _, cx| {
                    this.libhmk_reboot(cx);
                })))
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
    let has_recovery = parsed.page0_crc32.is_some();
    let power_str = power.clone();
    let is_stock = *slot == FirmwareSlot::StockHe101;
    let is_custom_update = !is_stock && app.conn.usb_mode == UsbMode::CustomLibhmk;

    let heading = if is_stock {
        format!("Switch back to Factory Stock (v{ver})?")
    } else if is_custom_update {
        format!("Update keyboard firmware to v{ver}?")
    } else {
        format!("Switch to Custom firmware (v{ver})?")
    };

    let fw_summary = if is_stock {
        format!("Factory Stock v{ver} ({kb_size} KB)")
    } else {
        format!("Custom Firmware v{ver} ({kb_size} KB)")
    };

    let check_row = |label: &'static str, detail: String| {
        div()
            .flex()
            .items_start()
            .gap_2()
            .child(div().pt(px(5.)).flex_none().child(div().size(px(7.)).rounded_full().bg(rgb(OK))))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(TEXT)).child(label))
                    .child(small_text(detail)),
            )
    };

    bg.child(
        body.child(card_title(&heading, false, true))
            .child(body_text(
                "Everything passed safety checks. Your keyboard's built-in factory recovery stays untouched, so you can always switch back.",
                false,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_4()
                    .rounded_lg()
                    .bg(rgb(PANEL_HI))
                    .border_1()
                    .border_color(rgb(LINE))
                    .child(check_row("Firmware file verified", fw_summary))
                    .when(has_recovery, |d| {
                        d.child(check_row(
                            "Built-in crash recovery",
                            "Ready — automatically recovers if anything goes wrong.".into(),
                        ))
                    })
                    .child(check_row(
                        "Power & sleep protection",
                        format!("{power_str} · PC sleep paused during update"),
                    )),
            )
            .child(info_box(if is_stock {
                "Keep the USB cable plugged in for about 5 seconds while updating. Your saved Stock settings will be restored automatically."
            } else if is_custom_update {
                "Keep the USB cable plugged in for about 3 seconds while updating. Your profiles, calibration, and lighting settings will stay saved."
            } else {
                "Keep the USB cable plugged in for about 3 seconds while updating. Your current Stock settings will be backed up first so you can switch back anytime."
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .pt_2()
                    .child(div().flex_1())
                    .child(button("fw-cancel", "Cancel", true).on_click(cx.listener(|this, _, _, cx| {
                        this.fw_confirm = None;
                        this.dialog = None;
                        cx.notify();
                    })))
                    .child(
                        primary("fw-go", if is_custom_update { "Update Keyboard" } else { "Install Firmware" }, !app.busy())
                            .on_click(cx.listener(|this, _, _, cx| {
                                if !this.busy() {
                                    this.confirm_flash_firmware(cx);
                                }
                            })),
                    ),
            ),
    )
}
