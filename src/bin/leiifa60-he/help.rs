//! Copy for every "?" help popover and built-in quick-reference guide.

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Topic {
    Actuation,
    RapidTrigger,
    RtSensitivity,
    RtSplit,
    Deadzone,
    Competitive,
    FalseTouch,
    VisualFeedback,
    SwitchSelector,
    PickSwitch,
    Calibration,
    CheckSwitches,
    Lighting,
    LightingEffect,
    LightingControls,
    CustomColors,
    Layers,
    Remap,
    Macros,
    Advanced,
    KeyboardSwitches,
    Nkro,
    WinLock,
    MacMode,
    WasdSwap,
    Backups,
    TachyonMode,
    ContinuousRt,
    CustomProfiles,
    CustomLayers,
    LayeredRgb,
    BrightnessCap,
    GamepadAnalog,
    PollingRate,
    CustomCalibration,
    FirmwareUpdater,
}

pub struct Help {
    pub title: &'static str,
    pub text: &'static [&'static str],
    /// Optional status note shown below the help copy.
    #[allow(dead_code)]
    pub unverified: Option<&'static str>,
}

impl Topic {
    /// Stable number for element ids.
    pub fn n(self) -> usize {
        self as usize
    }

    pub fn help(self) -> Help {
        let h = |title, text| Help { title, text, unverified: None };
        match self {
            Topic::Actuation => h(
                "Actuation Point",
                &[
                    "Sets how far a key must travel before it registers.",
                    "Use 0.3–1.0 mm for fast competitive response, or 1.2–2.0 mm for comfortable everyday typing.",
                ],
            ),
            Topic::RapidTrigger => h(
                "Rapid Trigger",
                &[
                    "Dynamically resets a key the instant it lifts and re-actuates the instant it presses back down.",
                    "Ideal for movement keys like WASD; keep it off on keys you rest on or hold steadily.",
                ],
            ),
            Topic::RtSensitivity => h(
                "Rapid Trigger Sensitivity",
                &[
                    "Distance a key must move up to release and down to press again once past its actuation point.",
                    "Start around 0.2–0.4 mm, then lower it for a sharper response as needed.",
                ],
            ),
            Topic::RtSplit => h(
                "Split Press & Release",
                &[
                    "Set independent travel distances for downward actuation and upward release.",
                    "A slightly larger release distance helps prevent accidental resets while holding a key.",
                ],
            ),
            Topic::Deadzone => h(
                "Deadzones",
                &[
                    "Buffers ignored at the top and bottom of key travel to filter out light resting touches and bottom-out wobble.",
                    "Raise the top deadzone to prevent stray presses, or the bottom deadzone to stop Rapid Trigger chatter at full press.",
                ],
            ),
            Topic::Competitive => h(
                "Competitive Mode",
                &[
                    "Prioritizes raw input speed with finer 0.01 mm actuation and Rapid Trigger steps across the board.",
                    "Best suited for ultra-low thresholds where maximum sensor resolution matters.",
                ],
            ),
            Topic::FalseTouch => h(
                "False-Touch Prevention",
                &[
                    "Filters sensor noise near full press so desk vibrations or switch wobble never cause unintended inputs.",
                    "Leave off for the most raw, unfiltered response.",
                ],
            ),
            Topic::VisualFeedback => h(
                "Live Key Travel",
                &[
                    "Displays real-time press depth for selected keys straight from the magnetic sensors.",
                    "Keys highlight as they cross the actuation line so you can dial in thresholds by feel.",
                ],
            ),
            Topic::SwitchSelector => h(
                "Switch Selector",
                &[
                    "Assigns the magnetic switch fitted under each key so sensor readings map accurately to millimeters.",
                    "After changing a switch type, save your changes and calibrate those keys.",
                ],
            ),
            Topic::PickSwitch => h(
                "Switch Model & Travel",
                &[
                    "Match each key to the exact magnetic switch installed, or choose a profile with the same total travel.",
                    "Accurate travel matching ensures every actuation and Rapid Trigger distance reads true.",
                ],
            ),
            Topic::Calibration => h(
                "Calibration",
                &[
                    "Records each switch's resting and bottom-out positions so distance readings stay accurate after swapping switches.",
                    "Press each highlighted key firmly to the bottom 2–3 times, then finish to save.",
                ],
            ),
            Topic::CheckSwitches => h(
                "Switch Travel Check",
                &[
                    "Press keys fully down to flag switches whose magnetic travel differs from the factory baseline.",
                    "Use flagged keys as a quick reference before assigning a matching switch profile.",
                ],
            ),
            Topic::Lighting => h(
                "Lighting",
                &[
                    "Choose a backlight effect, tune brightness and speed, or paint individual keys in Custom mode.",
                    "The live board preview updates as you edit; save when your setup is ready.",
                ],
            ),
            Topic::LightingEffect => h(
                "Backlight Effects",
                &[
                    "Switch between built-in ambient and reactive animations, or select Custom to display your per-key colors.",
                    "Dynamic effects follow your chosen speed and primary color.",
                ],
            ),
            Topic::LightingControls => h(
                "Brightness, Speed & Color",
                &[
                    "Adjust overall LED brightness, animation speed, and the primary RGB color used by effects.",
                    "Keeping brightness moderate helps maintain steady USB power on hubs and long cables.",
                ],
            ),
            Topic::CustomColors => h(
                "Per-Key RGB",
                &[
                    "Select keys on the board to assign individual RGB colors or switch specific LEDs off.",
                    "Shown whenever lighting is set to Custom mode.",
                ],
            ),
            Topic::Layers => h(
                "Layers",
                &[
                    "Expand your 60% layout with Base and Fn layers for arrows, F-keys, and system shortcuts.",
                    "Transparent keys on an Fn layer pass straight through to the base layer underneath.",
                ],
            ),
            Topic::Remap => h(
                "Key Remapping",
                &[
                    "Reassign any key across 4 layers by picking or dragging keycodes onto the board, or applying a layout preset.",
                    "Right-click any key to reset it to default.",
                ],
            ),
            Topic::Macros => h(
                "Macros",
                &[
                    "Record timed sequences of key presses, releases, and delays, then bind them to any key.",
                    "Pick a slot, build your sequence in order, and save to store it onboard.",
                ],
            ),
            Topic::Advanced => h(
                "Advanced Keys",
                &[
                    "Configure Rappy Snappy, Snappy Tappy (SOCD), Dynamic Keystroke (DKS), Mod Tap, and Toggle Key.",
                    "Bind multiple actions to press depth, tap vs. hold, or opposing key pairs for sharper control.",
                ],
            ),
            Topic::KeyboardSwitches => h(
                "Hardware Toggles",
                &[
                    "Control onboard keyboard modes including NKRO, Win Lock, Mac Mode, and WASD / Arrow Swap.",
                ],
            ),
            Topic::Nkro => h(
                "N-Key Rollover (NKRO)",
                &[
                    "Registers unlimited simultaneous keypresses over USB for gaming and fast typing.",
                    "Turn off (6KRO) only for older BIOS screens or KVM switches that require 6-key rollover.",
                ],
            ),
            Topic::WinLock => h(
                "Win Lock",
                &[
                    "Disables the Windows key so accidental taps never interrupt your game.",
                    "Also toggleable directly on the board with Fn + Left Win.",
                ],
            ),
            Topic::MacMode => h(
                "Mac Mode",
                &[
                    "Swaps Left Win and Left Alt for macOS Command placement and activates Mac media shortcuts.",
                    "Also toggleable directly on the board with Fn + M.",
                ],
            ),
            Topic::WasdSwap => h(
                "WASD / Arrow Swap",
                &[
                    "Swaps W, A, S, D with the Up, Left, Down, and Right arrow keys.",
                    "Also toggleable directly on the board with Fn + Right Shift.",
                ],
            ),
            Topic::Backups => h(
                "Backups & Restore",
                &[
                    "Export all profiles, lighting, keymaps, macros, and switch settings to a single backup file.",
                    "Preview any backup's contents before restoring it to your keyboard.",
                ],
            ),
            Topic::TachyonMode => h(
                "Tachyon Mode",
                &[
                    "Freezes RGB animations to eliminate LED update overhead for the most consistent competitive scan latency.",
                    "Static key lighting stays lit—turn Tachyon off anytime to resume moving effects.",
                ],
            ),
            Topic::ContinuousRt => h(
                "Continuous Rapid Trigger",
                &[
                    "Keeps Rapid Trigger active all the way until a key fully returns to rest, rather than stopping above actuation.",
                    "Enable for the fastest counter-strafing and repeat inputs.",
                ],
            ),
            Topic::CustomProfiles => h(
                "Onboard Profiles (P1–P4)",
                &[
                    "Store 4 independent setups in onboard memory—each with its own actuation, Rapid Trigger, keymap, advanced keys, and gamepad layout.",
                    "Switch profiles instantly, duplicate a favorite as a starting point, or reset one to defaults.",
                ],
            ),
            Topic::CustomLayers => h(
                "Layers (Main & Fn)",
                &[
                    "Use Main Layer for everyday typing and add up to 3 Fn layers for arrows, F-keys, and media controls.",
                    "Transparent keys on any Fn layer automatically fall through to the Main Layer underneath.",
                ],
            ),
            Topic::LayeredRgb => h(
                "Lighting Studio",
                &[
                    "Combine a Base Layer (static, gradient, or per-key paint) with up to 4 stackable Effect Layers, including Live RT Glow.",
                    "Start from a preset or fine-tune each layer's speed, direction, blend mode, and colors.",
                ],
            ),
            Topic::BrightnessCap => h(
                "Brightness Cap",
                &[
                    "Caps global brightness at 70% by default to keep USB power rock-solid on hubs and longer cables.",
                    "Unlock 100% on a direct, high-power USB-C port; switch back to 70% if you ever notice flicker.",
                ],
            ),
            Topic::GamepadAnalog => h(
                "Analog Gamepad",
                &[
                    "Maps magnetic key travel to smooth Xbox controller sticks and triggers for gradual steering, walking, and throttle control.",
                    "Assign keys directly or use a quick preset, then shape the feel with the response curve.",
                ],
            ),
            Topic::PollingRate => h(
                "USB Polling Rate",
                &[
                    "Choose 8000 Hz (0.125 ms) for minimum latency, or 1000 Hz (1 ms) for legacy BIOS and KVM compatibility.",
                    "Reboot the keyboard after changing this setting for the new rate to take effect.",
                ],
            ),
            Topic::CustomCalibration => h(
                "Switch Calibration",
                &[
                    "Measures exact rest and bottom-out points for every magnetic switch so millimeter readings stay precise.",
                    "Calibrate just your swapped or flagged keys—or the full board—while normal typing is safely paused.",
                ],
            ),
            Topic::FirmwareUpdater => h(
                "Firmware Updater",
                &[
                    "Update Custom firmware or return to Factory Stock over USB-C with automatic verification and settings backup.",
                    "Built-in factory recovery stays untouched—keep the cable connected for the few seconds while flashing completes.",
                ],
            ),
        }
    }
}

/// Quick-reference guide card shown on the Help page.
#[allow(dead_code)]
pub struct GuideSummary {
    pub title: &'static str,
    pub summary: &'static str,
    pub bullets: &'static [&'static str],
}

/// Built-in quick-reference guides for the Help tab.
#[allow(dead_code)]
pub const GUIDES: &[GuideSummary] = &[
    GuideSummary {
        title: "Performance & Rapid Trigger",
        summary: "Dial in actuation depth, instant reset sensitivity, and onboard gaming profiles.",
        bullets: &[
            "Actuation Point sets how far a key must travel to register: 1.2–2.0 mm suits typing; 0.3–1.0 mm suits fast games.",
            "Rapid Trigger releases a key the instant your finger lifts and re-actuates the instant it dips—ideal for movement keys like WASD.",
            "Continuous Rapid Trigger keeps Rapid Trigger active all the way until the key fully returns to rest.",
            "Store 4 independent setups in Profiles P1–P4 and press Save (or Ctrl+S) to write changes onboard.",
        ],
    },
    GuideSummary {
        title: "Switch Travel & Calibration",
        summary: "Match each key's switch travel and calibrate swapped switches for millimeter accuracy.",
        bullets: &[
            "Assign the matching switch travel (such as 3.4 mm, 3.5 mm, or 4.0 mm) for swapped keys so every distance reads true.",
            "Calibration captures each switch's rest and bottom-out points—run just swapped or flagged keys, or all 61 anytime.",
            "Press each highlighted key firmly to the bottom until it turns green, then save; typing is safely paused during calibration.",
        ],
    },
    GuideSummary {
        title: "Lighting Studio & Tachyon",
        summary: "Stack per-key colors and reactive layers, or freeze animations for pure competitive focus.",
        bullets: &[
            "Start from a preset or combine a Base Layer with up to 4 Effect Layers, including Live RT Glow.",
            "Brightness defaults to a 70% cap for rock-solid USB power; unlock 100% on a direct, high-power USB-C port.",
            "Enable Tachyon Mode to freeze animated effects and eliminate LED update overhead while playing.",
        ],
    },
    GuideSummary {
        title: "Remap, Macros & Gamepad",
        summary: "Customize every key across 4 layers, build macros, or drive analog controller sticks.",
        bullets: &[
            "Use Main Layer for normal typing and add up to 3 Fn layers for arrows, F-keys, media controls, and shortcuts.",
            "Macros trigger timed sequences of keystrokes and delays from a single key.",
            "Analog Gamepad converts magnetic key depth into smooth Xbox controller sticks and triggers with custom response curves.",
        ],
    },
    GuideSummary {
        title: "Advanced Keys",
        summary: "Unlock pro movement helpers and multi-action keys for competitive play and productivity.",
        bullets: &[
            "Rappy Snappy and Snappy Tappy (SOCD) resolve opposing keys like A and D cleanly for crisp counter-strafing.",
            "Dynamic Keystroke (DKS) triggers up to 4 actions across press and release depths on a single key.",
            "Mod Tap sends a normal key on tap and a modifier on hold; Toggle Key latches a key on and off with each press.",
        ],
    },
    GuideSummary {
        title: "Backups & Firmware Safety",
        summary: "Keep portable backups of your setup and update firmware safely over USB-C.",
        bullets: &[
            "Backups export all 4 profiles, lighting, macros, and keymaps to a single file and preview contents before restoring.",
            "Switch between 8000 Hz (lowest latency) and 1000 Hz (broadest compatibility) in General Settings, then reboot the board.",
            "The Firmware Updater verifies every image, pauses PC sleep, backs up your settings, and never touches factory recovery.",
        ],
    },
];
