/*
 * MADLIONS MAD60 HE V2 Ultra (AT32F405RCT7) board-specific safety & tuning config.
 */
#pragma once

/* Enable all MAD60 HE V2 USB-only safety layers:
 * - Reset_Handler masks IRQs, clears NVIC, sets SCB->VTOR = 0x08010000 (and restores after SystemInit)
 * - Page-0 self-CRC32 power-outage shield -> auto-reboot to 373B:210D
 * - Hardware WDT (~4.4-6.5 s) + WDT reset flag + SRAM crash cookie (0x20017FF0) -> auto-reboot to 373B:210D
 * - NMI/HardFault/BusFault/MemManage/UsageFault -> auto-reboot to 373B:210D
 * - Flash erase/write hard lower-bound lock (>= WL_BASE_ADDRESS), plus zero flash writes in Stage 1
 * - Accept stock 96 96 96 98 on Raw HID in addition to libhmk COMMAND_BOOTLOADER */
#define MAD60HE_V2_SAFE_BOOT 1

/* Stage 2 Full Hall-Effect & 8 kHz Scan Build:
 * Set to 1 for pure USB bring-up (no Hall/flash), or 0 for full 8 kHz Hall scan,
 * real typing, Rapid Trigger, XInput, and wear-leveled flash persistence! */
#define MAD60HE_BRINGUP_USB_ONLY 0

#if defined(MAD60HE_BRINGUP_USB_ONLY) && MAD60HE_BRINGUP_USB_ONLY
/* In Bring-Up Build #1, if the host PC does not mount/configure USB within 12 s,
 * automatically reboot straight back to DuckBread IAP (373B:210D)! */
#define MAD60HE_BRINGUP_AUTO_FALLBACK_MS 12000U

/* In Bring-Up Build #1, even after USB mounts, keep MAD60_CRASH_COOKIE armed and
 * auto-reboot back to DuckBread IAP (373B:210D) after 45 s unless a valid Raw HID
 * command (e.g. `mad60_iap_flash ping-libhmk`) has been processed! */
#define MAD60HE_BRINGUP_HID_CONFIRM_TIMEOUT_MS 45000U
#endif

/* Application base address (after 32 KB DuckBread IAP + 32 KB EasyFlash) */
#define MAD60_APP_BASE_ADDR 0x08010000UL

/* Enable Stage 4 Custom Layered AW20216S RGB Engine + Live RT Depth Glow +
 * Real Tachyon Mode (SPI3 @ 6.75 MHz in-spec + low-priority DMA1_CHANNEL2) */
#define MAD60HE_V2_RGB_ENABLED 1

/* 168 MHz @ 1.2V, true in-spec 28.0 MHz ADC (ADC_DIV_6 applied after adc_reset):
 * 28.5-cycle sample time (1.018 us — 54% longer real S/H window than v2.08's
 * zero-bleed 0.662 us) + active-only 61-key per-mux sequences + 19 us hardware
 * TMR3_TRGOUT RC settling gives ~4.0 kHz tear-free double-buffered scan with
 * 3x lower ADC switching power and true 8 kHz USB HS. */
#define ADC_NUM_SAMPLE_CYCLES ADC_SAMPLETIME_28_5

/* Adaptive Q4 EMA thresholds (ADC counts) & rest/bottom-out stability tuning:
 * - Rest deadband 9 cnt (~0.09-0.11 mm noise gate on MAD60 512 Hall sensors,
 *   stock-style gate-only without subtracting deadband from the LUT origin):
 *   with true 28 MHz ADC + 28.5-cycle S/H, measured board noise across all 61
 *   keys is 0.457 cnt mean SD (0.70 cnt max SD, 5 cnt max spread).
 * - Bottom-out deadband 40 cnt (~0.03 mm near magnet): locks full presses
 *   cleanly at 255 without finger-pressure wobble or flex overshoot.
 * - Med/Fast thresholds 3/6 cnt with 1/8 quiet shift: keeps 0.46-0.70 cnt rest
 *   noise inside 1/8 smoothing while shallow osu!/RT stream reversals engage
 *   1/4 and 1/2 immediately (~0.5-1.0 ms lag instead of 3.0-3.7 ms). */
#define MATRIX_REST_DEADBAND 9U
#define MATRIX_BOTTOM_DEADBAND 40U
#define MATRIX_CALIBRATION_SWAP_MARGIN 120U
#define MATRIX_MED_DELTA_COUNTS 3U
#define MATRIX_FAST_DELTA_COUNTS 6U
#define MATRIX_DRIFT_INTERVAL_MS 200U
#define MATRIX_DRIFT_UP_LIMIT 14U
#define MATRIX_DRIFT_DOWN_LIMIT 14U

/* Default per-key Type 3 Hall curve bitmask (Geonworks Raptor HE V2, 3.4 mm)
 * used as fallback; runtime per-key switch types come from
 * `switch_types_raptor_mask()`:
 * - Key 37: L (Row 2, Col 9, KC_L)
 * - Key 39: ' (Row 2, Col 11, KC_QUOT)
 * All other 59 keys default to the MAD60 512 Type 4 Wanci curve. */
#define MATRIX_RAPTOR_KEY_MASK ((1ULL << 37) | (1ULL << 39))
