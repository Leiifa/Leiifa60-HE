//! Small motion helpers: ease-out timing and the hover fade.
//!
//! GPUI's `.hover(..)` style switches instantly, so buttons and menu items
//! track their own hover state here and blend their background over
//! [`HOVER_MS`]. The window asks for animation frames only while a fade is
//! running ([`hover_animating`]). The keyboard, sliders and drag-selection
//! don't use any of this, so they stay instant.

use gpui::{Animation, Div, Hsla, Rgba, Stateful, prelude::*, rgb};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub const HOVER_MS: u64 = 150;
/// Menus, page changes, dialogs, toasts.
pub const MOVE_MS: u64 = 200;

const HOVER_SETTLE: Duration = Duration::from_millis(HOVER_MS + 20);

/// Cubic ease-out.
pub fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// A one-shot ease-out animation of `ms` milliseconds.
pub fn anim(ms: u64) -> Animation {
    Animation::new(Duration::from_millis(ms)).with_easing(ease_out)
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

thread_local! {
    static HOVER: RefCell<HashMap<String, (bool, Instant)>> = RefCell::new(HashMap::new());
    static ANIM_UNTIL: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// 0 = not hovered, 1 = hovered, eased in between.
fn level(key: &str) -> f32 {
    HOVER.with(|h| {
        h.borrow().get(key).map_or(0.0, |&(on, at)| {
            let t = ease_out(at.elapsed().as_millis() as f32 / HOVER_MS as f32);
            if on { t } else { 1.0 - t }
        })
    })
}

/// True while any hover fade is still moving (O(1) timestamp check).
pub fn hover_animating() -> bool {
    ANIM_UNTIL.with(|until| match until.get() {
        Some(t) if Instant::now() < t => true,
        Some(_) => {
            until.set(None);
            false
        }
        None => false,
    })
}

fn set(key: &str, on: bool) {
    let now = Instant::now();
    HOVER.with(|h| {
        let mut m = h.borrow_mut();
        // Prune completed fade-outs so dynamic keys never accumulate unboundedly.
        if m.len() > 64 {
            m.retain(|k, &mut (is_on, at)| is_on || k == key || now.saturating_duration_since(at) < HOVER_SETTLE);
        }
        match m.get_mut(key) {
            // start from where the fade is now, so quick in/out doesn't jump
            Some(e) if e.0 != on => {
                let done = (e.1.elapsed().as_millis() as f32 / HOVER_MS as f32).min(1.0);
                let back = Duration::from_millis(((1.0 - done) * HOVER_MS as f32) as u64);
                *e = (on, now.checked_sub(back).unwrap_or(now));
                ANIM_UNTIL.with(|u| u.set(Some(now + HOVER_SETTLE)));
            }
            Some(_) => {}
            None => {
                m.insert(key.to_string(), (on, now));
                ANIM_UNTIL.with(|u| u.set(Some(now + HOVER_SETTLE)));
            }
        }
    });
}

fn mix(base: Option<u32>, hi: u32, t: f32) -> Hsla {
    let h: Rgba = rgb(hi);
    match base {
        None => Rgba { a: t, ..h }.into(),
        Some(b) => {
            let b: Rgba = rgb(b);
            Rgba { r: lerp(b.r, h.r, t), g: lerp(b.g, h.g, t), b: lerp(b.b, h.b, t), a: 1.0 }.into()
        }
    }
}

/// Background that fades from `base` (None = see-through) to `hi` while
/// hovered. `enabled = false` keeps the base colour.
pub fn hover_bg(el: Stateful<Div>, key: impl Into<String>, base: Option<u32>, hi: u32, enabled: bool) -> Stateful<Div> {
    let key = key.into();
    let t = if enabled { level(&key) } else { 0.0 };
    let el = if t > 0.001 || base.is_some() { el.bg(mix(base, hi, t)) } else { el };
    el.on_hover(move |on, window, _| {
        set(&key, *on);
        window.refresh();
    })
}
