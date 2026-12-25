//! Copy for every "?" help popover and built-in quick-reference guide.

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Topic {
    Actuation, RapidTrigger, RtSensitivity, RtSplit, Deadzone, Competitive, FalseTouch, VisualFeedback,
    SwitchSelector, PickSwitch, Calibration, CheckSwitches, Lighting, LightingEffect, LightingControls,
    CustomColors, Layers, Remap, Macros, Advanced, KeyboardSwitches, Nkro, WinLock, MacMode, WasdSwap,
    Backups, TachyonMode, AntiTouch, HyperTachyon, TournamentSafe, ContinuousRt, CustomProfiles, CustomLayers, LayeredRgb, LightingIndicators,
    BrightnessCap, GamepadAnalog, PollingRate, CustomCalibration, FirmwareUpdater,
}

pub struct Help {
    pub title: &'static str,
    pub text: &'static [&'static str],
    #[allow(dead_code)]
    pub unverified: Option<&'static str>,
}

impl Topic {
    pub fn n(self) -> usize { self as usize }

    pub fn help(self) -> Help {
        let (title, text): (&'static str, &'static [&'static str]) = match self {
            Self::Actuation => ("Actuation point", &[
                "Sets how far a key must travel before it registers.",
                "Use 0.3 to 1.0 mm for fast game input, or 1.2 to 2.0 mm for everyday typing.",
            ]),
            Self::RapidTrigger => ("Rapid Trigger", &[
                "Resets a key as soon as it moves up and presses it again as soon as it moves down.",
                "Use it on movement keys like WASD. Keep it off on keys you rest your fingers on or hold steady.",
            ]),
            Self::RtSensitivity => ("Rapid Trigger sensitivity", &[
                "Sets how far a key must move up to release and down to press again once it passes the actuation point, in native 0.01 mm steps on LeiifaMLv2 v2.15+.",
                "0.05–0.10 mm is the esports recommended sweet spot for zero-chatter counter-strafing and osu! streams. Ultra-fine 0.01–0.04 mm steps work best in the lower half of key travel.",
            ]),
            Self::RtSplit => ("Split press and release", &[
                "Sets separate travel distances for pressing down and releasing up.",
                "A slightly larger release distance helps prevent accidental resets while you hold a key.",
            ]),
            Self::Deadzone => ("Deadzones", &[
                "Ignores small movement at the top and bottom of key travel to filter out resting fingers and bottom-out wobble.",
                "Raise the top deadzone to stop stray presses, or raise the bottom deadzone to stop Rapid Trigger chatter at full press.",
            ]),
            Self::Competitive => ("Competitive mode", &[
                "Uses finer 0.01 mm actuation and Rapid Trigger steps across the whole keyboard.",
                "Enable it when you want the smallest available sensor steps.",
            ]),
            Self::FalseTouch => ("False-touch prevention", &[
                "Filters sensor noise near full press so desk bumps and switch wobble do not cause stray inputs.",
                "Leave it off for unfiltered sensor readings.",
            ]),
            Self::VisualFeedback => ("Live key travel", &[
                "Shows real-time press depth for selected keys straight from the magnetic key sensors.",
                "Each key highlights when it crosses the actuation line.",
            ]),
            Self::SwitchSelector => ("Switch selector", &[
                "Matches each key to the magnetic switch installed under it so sensor readings convert accurately to millimeters.",
                "After changing a switch type, save your changes and calibrate those keys.",
            ]),
            Self::PickSwitch => ("Switch model and travel", &[
                "Pick the exact magnetic switch installed under each key, or pick a profile with the same total travel.",
                "Matching the total travel keeps actuation and Rapid Trigger distances accurate.",
            ]),
            Self::Calibration => ("Switch calibration", &[
                "Records each switch's resting and bottom-out positions so millimeter readings stay accurate after swapping switches.",
                "Press each highlighted key all the way down 2 to 3 times, then finish to save.",
            ]),
            Self::CheckSwitches => ("Switch travel check", &[
                "Press keys all the way down to spot switches whose magnetic travel differs from the factory baseline.",
                "Use flagged keys as a guide before you assign a switch profile.",
            ]),
            Self::Lighting => ("Lighting", &[
                "Pick a backlight effect, adjust brightness and speed, or paint individual keys in Custom mode.",
                "The keyboard preview updates as you edit. Save when your setup is ready.",
            ]),
            Self::LightingEffect => ("Backlight effects", &[
                "Switch between built-in ambient and reactive animations, or pick Custom to show per-key colors.",
                "Animated effects use your chosen speed and primary color.",
            ]),
            Self::LightingControls => ("Brightness, speed, and color", &[
                "Adjust LED brightness, animation speed, and the primary RGB color for effects.",
                "Keeping brightness moderate helps maintain steady USB power on hubs and long cables.",
            ]),
            Self::CustomColors => ("Per-key RGB", &[
                "Select keys on the keyboard to assign individual colors or turn specific LEDs off.",
                "Per-key colors appear when lighting is set to Custom mode.",
            ]),
            Self::Layers => ("Layers", &[
                "Use Base and Fn layers to fit arrows, F-keys, and system shortcuts onto your 60% layout.",
                "Transparent keys on an Fn layer pass through to the base layer underneath.",
            ]),
            Self::Remap => ("Key remapping", &[
                "Reassign any key across 4 layers by clicking or dragging bindings onto the keyboard, or by applying a layout preset.",
                "Right-click any key to reset it to default.",
            ]),
            Self::Macros => ("Macros", &[
                "Build timed sequences of key presses, releases, and delays, then bind them to any key.",
                "Pick a slot, add your steps in order, and save to store the macro in onboard memory.",
            ]),
            Self::Advanced => ("Advanced keys", &[
                "Set up Rappy Snappy, Snappy Tappy, Dynamic Keystroke, Mod Tap, and Toggle Key.",
                "Assign multiple actions by press depth, tap and hold timing, or opposing key pairs.",
            ]),
            Self::KeyboardSwitches => ("Hardware toggles", &[
                "Control onboard keyboard toggles including NKRO, Win Lock, Mac Mode, and WASD arrow swap.",
            ]),
            Self::Nkro => ("N-key rollover", &[
                "Registers unlimited simultaneous keypresses over USB for gaming and fast typing.",
                "Turn off to use 6-key rollover only for older BIOS screens or KVM switches.",
            ]),
            Self::WinLock => ("Win Lock", &[
                "Disables the Windows key so accidental taps do not interrupt your game.",
                "You can also toggle it on the keyboard with Fn + Left Win.",
            ]),
            Self::MacMode => ("Mac Mode", &[
                "Swaps Left Win and Left Alt for macOS Command placement and enables Mac media shortcuts.",
                "You can also toggle it on the keyboard with Fn + M.",
            ]),
            Self::WasdSwap => ("WASD and arrow swap", &[
                "Swaps W, A, S, and D with the Up, Left, Down, and Right arrow keys.",
                "You can also toggle it on the keyboard with Fn + Right Shift.",
            ]),
            Self::Backups => ("Backups and restore", &[
                "Export all profiles, lighting, keymaps, macros, and switch settings to a single backup file.",
                "Inspect any backup before restoring it to your keyboard.",
            ]),
            Self::TachyonMode => ("Tachyon Mode", &[
                "Pauses RGB animations to remove LED update overhead during play.",
                "Static key lighting stays lit for dark rooms. When enabled, Tachyon 2.0 activates automatically.",
            ]),
            Self::AntiTouch => ("Anti-accidental touch", &[
                "Controls top-of-travel filtering with a smooth ramp (zero deadband cliff).",
                "Leave off for a true 0.10 mm gaming gate. Turn on for a light ~0.16 mm rest shield if resting fingers cause misfires.",
            ]),
            Self::HyperTachyon => ("Tachyon 2.0", &[
                "Overclocks up to 8 priority keys across at most 4 hardware mux groups whenever Tachyon Mode is on (~27.1 kHz for 1 key, ~19.2 kHz for 2-key osu!, ~14.7 kHz for WASD).",
                "Capping at 4 distinct mux groups guarantees >11 kHz priority scan and keeps remaining keys scanning cleanly (5.25 kHz normal, ~1.8–3.4 kHz during Tachyon 2.0).",
            ]),
            Self::TournamentSafe => ("Tournament Safe Mode", &[
                "Enforces strict 1:1 physical-key compliance for Valve CS2, ESL/FACEIT, Riot Vanguard, and osu! rulesets directly in firmware.",
                "Disables SOCD Null-Bind, hardware Macros, and multi-action Dynamic Keystrokes while keeping Rapid Trigger (0.01 mm), 8,000 Hz USB, and Tachyon 2.0 at full speed.",
            ]),
            Self::ContinuousRt => ("Continuous Rapid Trigger", &[
                "Keeps Rapid Trigger active until a key returns all the way to rest, rather than stopping above the actuation point.",
                "Enable it for fast repeated taps and counter-strafing.",
            ]),
            Self::CustomProfiles => ("Onboard profiles P1 to P4", &[
                "Store 4 separate setups in onboard memory. Each profile holds its own actuation, Rapid Trigger, keymap, advanced keys, and gamepad layout.",
                "Switch profiles anytime, copy one as a starting point, or reset a profile to defaults.",
            ]),
            Self::CustomLayers => ("Main and Fn layers", &[
                "Use the Main Layer for everyday typing and add up to 3 Fn layers for arrows, F-keys, and media controls.",
                "Transparent keys on an Fn layer fall through to the Main Layer underneath.",
            ]),
            Self::LayeredRgb => ("Layered lighting", &[
                "Combine a Base Layer with up to 4 Effect Layers, including RT Glow.",
                "Start from a preset or adjust each layer's speed, direction, blend mode, and colors.",
            ]),
            Self::LightingIndicators => ("Caps Lock and Fn indicators", &[
                "Lights Caps Lock while system Caps Lock is active, and highlights mapped keys while you hold Fn 1, Fn 2, or Fn 3.",
                "Choose a single layer color or Smart Groups for Navigation, F-Keys, Media, and System keys. You can also highlight the active profile and show indicators in Tachyon Mode.",
            ]),
            Self::BrightnessCap => ("Brightness cap", &[
                "Caps global brightness at 70% by default to keep USB power steady on hubs and long cables.",
                "Unlock 100% on a direct, high-power USB-C port. Switch back to 70% if you notice flicker.",
            ]),
            Self::GamepadAnalog => ("Analog gamepad", &[
                "Maps magnetic key travel to Xbox controller sticks and triggers for gradual steering, walking, and throttle control.",
                "Assign keys directly or use a preset, then adjust the response curve.",
            ]),
            Self::PollingRate => ("USB polling rate", &[
                "Choose 8000 Hz at 0.125 ms for lowest latency, or 1000 Hz at 1 ms for older BIOS and KVM compatibility.",
                "Reboot the keyboard after changing this setting so the new rate takes effect.",
            ]),
            Self::CustomCalibration => ("Switch calibration", &[
                "Measures the rest and bottom-out points for each magnetic switch so millimeter readings stay accurate.",
                "Calibrate only your swapped or flagged keys, or calibrate all 61 keys. Normal typing is paused until you finish.",
            ]),
            Self::FirmwareUpdater => ("Firmware updater", &[
                "LeiifaMLv2 firmware is built into Leiifa60 HE. Install or update over USB-C without extra files, or load a standalone .bin file with \"Load .bin...\".",
                "Click \"Check for updates\" to check GitHub Releases on demand and download verified updates in one click. Factory recovery stays untouched during updates.",
            ]),
        };
        Help { title, text, unverified: None }
    }
}

#[allow(dead_code)]
pub struct GuideSummary {
    pub title: &'static str,
    pub summary: &'static str,
    pub bullets: &'static [&'static str],
}

#[allow(dead_code)]
pub const GUIDES: &[GuideSummary] = &[
    GuideSummary {
        title: "Performance and Rapid Trigger",
        summary: "Set actuation depth, reset sensitivity, and onboard gaming profiles.",
        bullets: &[
            "Actuation point sets how far a key must travel to register. Use 1.2 to 2.0 mm for typing, or 0.3 to 1.0 mm for fast games.",
            "Rapid Trigger releases a key as soon as your finger lifts and presses it again as soon as your finger moves down. It works well on movement keys like WASD.",
            "Continuous Rapid Trigger keeps Rapid Trigger active until the key returns all the way to rest.",
            "Store 4 separate setups in Profiles P1 to P4 and press Save or Ctrl+S to write changes to onboard memory.",
        ],
    },
    GuideSummary {
        title: "Switch travel and calibration",
        summary: "Match each key's switch travel and calibrate swapped switches for accurate millimeter readings.",
        bullets: &[
            "Assign the matching switch travel, such as 3.4 mm, 3.5 mm, or 4.0 mm, for swapped keys so every distance reads accurately.",
            "Calibration records each switch's rest and bottom-out points. Run it on swapped keys, flagged keys, or all 61 keys.",
            "Press each highlighted key all the way down until it turns green, then save. Normal typing is paused during calibration.",
        ],
    },
    GuideSummary {
        title: "Layered lighting and Tachyon Mode",
        summary: "Stack per-key colors and reactive layers, configure Caps Lock and Fn indicators, or pause animations.",
        bullets: &[
            "Start from a preset or combine a Base Layer with up to 4 Effect Layers, including RT Glow.",
            "Use indicators to light Caps Lock and highlight mapped Fn keys by layer color or Smart Groups.",
            "Brightness defaults to a 70% cap for steady USB power. Unlock 100% on a direct, high-power USB-C port.",
            "Turn on Tachyon Mode to pause animated effects and remove LED update overhead while playing.",
        ],
    },
    GuideSummary {
        title: "Remap, macros, and gamepad",
        summary: "Customize every key across 4 layers, build macros, or drive analog controller sticks.",
        bullets: &[
            "Use the Main Layer for normal typing and add up to 3 Fn layers for arrows, F-keys, media controls, and shortcuts.",
            "Macros run timed sequences of keystrokes and delays from a single key.",
            "Analog gamepad converts magnetic key depth into Xbox controller sticks and triggers with custom response curves.",
        ],
    },
    GuideSummary {
        title: "Advanced keys",
        summary: "Set up opposing-key rules and multi-action keys for games and daily work.",
        bullets: &[
            "Rappy Snappy and Snappy Tappy resolve opposing keys like A and D for clean counter-strafing.",
            "Dynamic Keystroke triggers up to 4 actions at different press and release depths on one key.",
            "Mod Tap sends one key on tap and another on hold. Toggle Key latches a key on and off with each tap.",
        ],
    },
    GuideSummary {
        title: "Backups and firmware safety",
        summary: "Save portable backups of your setup and update firmware over USB-C.",
        bullets: &[
            "Backups export all 4 profiles, lighting, macros, and keymaps to one file. Inspect any backup before restoring.",
            "Switch between 8000 Hz for lowest latency and 1000 Hz for older BIOS or KVM compatibility in General settings, then reboot the keyboard.",
            "The firmware updater verifies every image, pauses PC sleep, backs up your Stock HE 1.01 settings, and leaves factory recovery untouched.",
        ],
    },
];
