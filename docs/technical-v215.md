# LeiifaMLv2 v2.15 architecture and verification

This document describes the firmware architecture, signal processing, wire protocol, hardware protection, and offline verification results for LeiifaMLv2 v2.15 on the MADLIONS MAD60 HE V2. The board runs an AT32F405RCT7 Cortex-M4F microcontroller at 168 MHz with a native High-Speed USB controller and nine parallel `NMUX1308PW` 8-channel analog multiplexers.

## Hardware scan pipeline and USB 8 kHz timing

- **In-spec 28 MHz ADC sampling.** The ADC runs at 28 MHz with full 28.5-cycle sampling per channel instead of overclocking the converter. Full-board scanning runs at 4,542.9 Hz, and 2-key Hyper-Tachyon priority scanning runs at 17,637.8 Hz.
- **Zero-wait-state SRAM hot path.** `matrix_scan`, the TinyUSB packet path, and `DMA1_Channel1_IRQHandler` execute from SRAM with 0 wait states. `DMA1_Channel1_IRQHandler` uses 357 instructions, 52 B of stack, and 158 cycles, or 0.940 microseconds per interrupt.
- **Zero Flash veneers, FPU, or division in the hot path.** Static analysis confirms 0 Flash veneers in `matrix_scan`, 0 FPU instructions, and 0 hardware division instructions in the scan loop. Span normalization uses a precomputed 16-bit reciprocal `span_inv_q16` with single-cycle multiplication.
- **Zero-IRQ TMR2 USB 8 kHz SOF phase lock.** TMR2 aligns scan completion to the 125-microsecond USB High-Speed Start-of-Frame interval without adding timer interrupts. Atomic just-in-time HID coalescing with a `-420` tick `XFERC` offset cuts USB 8 kHz SOF jitter sigma from 36.1 microseconds in v2.14 to 5.89 microseconds in v2.15, an 83.7% reduction.
- **Deep-idle sleep and power reduction.** Between active bursts, the microcontroller spends 94.5% of its time in `__WFI()` sleep with a 5.48% deep-idle CPU load and a 24.04% active-idle CPU load. Deep-idle power drops from 243.1 mW to 194.5 mW, lowering die temperature rise from 12.2 °C to 9.7 °C with a 0 ns wake delay on the next press.
- **Reduced host polling load.** USB High-Speed endpoint intervals use `bInterval = 1` for keyboard HID, `2` for Raw HID, and `4` for consumer HID and XInput. This cuts Windows xHCI polling traffic by 56% while keeping keyboard reports at native 8,000 Hz.

## Signal processing in DSP v3

- **Six-switch SRAM micron lookup tables.** Six 257-entry `uint16_t` lookup tables in 0-wait-state SRAM map normalized ADC counts to travel in micrometers from 0 to 4,000 for switch types 3 through 8. Wanci switch linearity RMSE drops from 28.8 micrometers to 5.3 micrometers, a 5.4x improvement.
- **Velocity-conditioned filtering.** DSP v3 pairs a Mahalanobis velocity-conditioned innovation gate with a leaky 3/4 CUSUM-adaptive Q4 filter and zero-overshoot velocity lead. Ballistic 150 mm/s keystroke latency drops from 393.8 microseconds in v2.14 to 166.4 microseconds in v2.15, a 57.7% reduction, while rejecting 100% of hovered 40-count EMI spikes.
- **Neighbor-slam mux crosstalk shield.** `key_mux_prev[61]` tracks the prior active key on each shared `NMUX1308PW` channel. Bleed estimation requires at least 4 counts of positive deflection before raising `bleed_est` and clamps effective subtraction to `min(bleed_est, raw_d)`. This eliminates +113-count neighbor-slam ghost presses and stops op-amp recharge overshoot from pulling resting baselines downward.
- **Rebound and snap-back guards.** An 8 ms, 300-micrometer bottom-out rebound clamp and a 6 ms top-out snap-back guard prevent double triggers on hard releases and rapid streams. In simulation, 240 BPM and 300 BPM osu! streams at 0.05 mm Rapid Trigger produce 0 chatter hits and an Unstable Rate of 1.66.
- **IQR-gated common-mode rail canceller.** Single-scan common-mode rail tracking samples 16 keys across a coprime `+4 mod 61` spatial stride, requires 75% unanimity with an interquartile range of at most 12 counts, and excludes busy or crosstalk-affected channels. Unlike blind `VREFINT` scaling, it produces 0 micrometers of false shift during a 60 mV rail droop.
- **Dual-layer thermal drift and MagSafe recovery.** Common-mode thermal drift uses a 25% trimmed mean across quiet channels, paired with slow NdFeB magnetic span feedforward at `-0.12%` per °C. Per-key differential drift freezes whenever another key on the same ADC channel is active. Fast downward recovery activates only after a sustained 600 ms quiet drop past 14 counts, clearing MagSafe magnet removal without dragging resting baselines during normal play.
- **State-machine fixes.** Non-continuous Rapid Trigger uses a symmetric reset threshold `max(0, act - eff_rt_dn)`, eliminating 1,383/s hover chatter. Dynamic Keystroke evaluates `RELEASE_FROM_BOTTOM_OUT` before `RELEASE` to prevent single-frame snap-release stuck keys, cuts non-conflicting press delay from 31.2 ms to 0.44 ms, and runs `deferred_action_process()` before `hid_send_reports()`. SOCD unregisters the opposing key before registering the new key, Rappy Snappy adds 20 micrometers of hysteresis, and XInput gamepad output uses native 16-bit scaling.

## Zero-wipe ACT2 protocol and host sync

- **Zero-wipe persistence.** `eeconfig_t` stays at `EECONFIG_VERSION = 0x0105`, so upgrading from v2.14 keeps all saved profiles and calibration intact. High-resolution actuation data lives in a 988 B CRC32-checked `ACT2` sidecar at offset 6656 (`WL_VIRTUAL_SIZE - 1536`) in the wear-leveled flash region.
- **0.005 mm wire resolution.** Each key stores 4 bytes packed in little-endian order: 10-bit actuation point, 10-bit Rapid Trigger press distance, and 10-bit Rapid Trigger release distance in 0.005 mm units from 0 to 800, plus continuous-mode and valid flags. Desktop and web apps expose 0.01 mm UI steps with exact 0.005 mm headroom on the wire.
- **Raw HID opcodes.** `0xF1` reads `ACT2` records at 15 keys per packet, `0xF2` writes `ACT2` records, and `0xF3` returns live ADC counts and 1-micrometer travel for 15 keys per packet. The firmware mirrors `ACT2` changes with legacy `0x82`, `0x83`, and `0x05` commands so older host tools continue to work.
- **Tournament Safe mode and priority mux cap.** `PERF_FLAG_TOURNAMENT_SAFE` is bit 2 (`0x04`) in `PRF1`. When enabled, the firmware bypasses SOCD Null-Bind, macros, and multi-action DKS while keeping Rapid Trigger, 8 kHz USB, and Hyper-Tachyon active. Both firmware and host apps cap distinct priority mux groups to 4 so background scanning stays fast.
- **Extended `0xEE` health telemetry.** Unused tail bytes in the `0xEE` health reply report `scan_to_usb_us`, `sof_jitter_us`, `min_vdda_mv`, `wl_erase_count`, `pvm_brownout_count`, and `fw_feature_flags` without breaking older parsers.

## Silicon protection and flash safety

- **Three-region Cortex-M4 Hardware MPU.** The Memory Protection Unit runs with 0 cycle overhead and configures a 32 B stack overflow guard, a read-only SRAM code region, and a read-only factory bootloader region.
- **2.9 V PVM brown-out fence.** `board_init()` enables `PWC_PVM_VOLTAGE_2V9`. During a brown-out, `flash_erase()` and `flash_write()` refuse to run, and boot wear-leveling falls back to RAM-only mode instead of corrupting flash.
- **Debounced flash wear protection.** Config and profile writes flush from RAM after a 1,500 ms debounce once all keys are at rest, with a 5 s consolidation cooldown. Bootloader entry (`SP_BOOT`) forces an immediate flush before resetting.
- **Four-times faster Page-0 Safe-Boot.** Page-0 integrity verification uses a 16-entry nibble CRC32 lookup table in 1,220 B of the 2,048 B Page-0 budget, matching zlib CRC32 bit for bit and cutting cold boot time from 450 ms to 115 ms.
- **Command sanitization.** `commands.c` normalizes all boolean fields, checks actuation, null-bind, and gamepad bounds, masks reserved flag bits, caps macro length at 128 steps, and blocks `SP_BOOT` and profile-switch keycodes inside macros and advanced keys.

## Verification results and release binary

All firmware verification ran offline against the compiled ARM ELF and host simulation suite without touching a live keyboard.

| Suite | Result | Scope |
| :--- | :--- | :--- |
| Core firmware gates | 15 of 15 pass | `G0` and `D1` through `D14` covering scan rate, USB SOF jitter, CPU load, power, linearity, latency, and chatter |
| Adversarial torture suite | 11 of 11 pass | `A1` through `A11` covering EMI spikes, neighbor-slam crosstalk, rail droop, thermal drift, MagSafe removal, DKS snap-release, and shared-mux recharge overshoot |
| Silicon static checks | 10 of 10 pass | MPU regions, Page-0 CRC32, stack margin, zero hot-path veneers, zero FPU, zero division, and flash/SRAM bounds |
| Rust desktop and CLI tests | 96 of 96 pass | Protocol codecs, `ACT2` sync, IAP offline verifier, and UI state logic |
| Web configurator tests | 82 of 82 pass | Layout, `ACT2` and `PRF1` codecs, offline IAP verifier, and bundled binary integrity |

Release IAP firmware metadata for `firmware/builds/mad60he-v2-stage4-rgb-iap.bin`:

- **Version:** LeiifaMLv2 v2.15
- **IAP image size:** 78,878 B across 39 flash pages, containing a 78,860 B raw payload
- **Page-0 Safe-Boot size:** 1,220 B of 2,048 B budget
- **MD60 CRC32:** `0x0AA042B4`
- **IAP container checksum:** `0x54DF2253`
- **SHA-256:** `B8ADA195503D3B8142F7E2B72B6375C5476F0750B462A1EF2607AAE7A72C4089`
