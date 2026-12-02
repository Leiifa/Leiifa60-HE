//! Files the window loads by path: the icons in assets/icons (the reference
//! app's own, mostly Material Symbols; see assets/icons/README.md). Embedded in the exe.

use gpui::{AssetSource, Result, SharedString};
use std::borrow::Cow;

pub struct Assets;

macro_rules! icons {
    ($($n:literal),* $(,)?) => {
        const ICONS: &[(&str, &[u8])] = &[$((concat!("icons/", $n, ".svg"), include_bytes!(concat!("../../../assets/icons/", $n, ".svg")))),*];
    };
}

icons!(
    "actuation", "advanced", "arrow-back", "backup", "check", "chev-down", "chev-up", "close", "doc",
    "eyedropper", "fx-breath", "fx-custom", "fx-cycle", "fx-off", "fx-reactive", "fx-static", "fx-wave",
    "general", "help", "info", "keyboard", "leiifa-mark", "lighting", "media", "minus", "mouse", "quick", "rapid",
    "redo", "remap", "search", "settings", "sidebar-collapse", "sidebar-expand", "switch", "trash",
    "undo", "warning",
    // Official Wootility icons for Advanced Keys, Remap Presets, and Key Symbols
    "ak-rs", "ak-socd", "ak-dks", "ak-mt", "ak-tgl",
    "preset-default", "preset-function", "preset-dvorak", "preset-colemak", "preset-workman", "preset-1337", "preset-abc",
    "key-arrow-up", "key-arrow-down", "key-arrow-left", "key-arrow-right",
    "key-media-play", "key-media-next", "key-media-prev", "key-media-stop",
    "key-vol-mute", "key-vol-up", "key-vol-down", "key-bright-up", "key-bright-down",
    "key-mouse-l", "key-mouse-r", "key-mouse-m", "key-mouse-4", "key-mouse-5",
    "cat-basic", "cat-extended",
);

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(ICONS.iter().find(|(p, _)| *p == path).map(|(_, b)| Cow::Borrowed(*b)))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(ICONS.iter().filter(|(p, _)| p.starts_with(path)).map(|(p, _)| SharedString::from(*p)).collect())
    }
}
