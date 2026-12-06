/*
 * Onboard per-key physical switch type persistence ("SWT1") for MADLIONS
 * MAD60 HE V2 Ultra (AT32F405RCT7) — Custom Firmware v2.10+.
 *
 * Zero hot-path overhead: loaded once at boot from wear-leveled flash and
 * accessed only by Raw HID commands 0xEC (GET) and 0xED (SET).
 */
#pragma once

#include "common.h"

#define SWITCH_TYPE_DEFAULT 4U /* Factory Wanci 3.5 mm */
#define SWITCH_TYPE_MIN 3U
#define SWITCH_TYPE_MAX 9U

/**
 * @brief Load persisted per-key switch types from wear-leveled flash (or
 *        default all 61 slots to SWITCH_TYPE_DEFAULT without writing flash).
 */
void switch_types_init(void);

/**
 * @brief Reset all 61 switch types to SWITCH_TYPE_DEFAULT and persist.
 *
 * @return true if persistence succeeded.
 */
bool switch_types_reset(void);

/**
 * @brief Copy the 61 current per-key switch types into `out`.
 */
void switch_types_get(uint8_t out[NUM_KEYS]);

/**
 * @brief Sanitize (`3..9`, else `4`), store in RAM, and persist 61 switch types
 *        into wear-leveled flash without disturbing eeconfig, RGB2, or IND1.
 *
 * @return true if persistence succeeded.
 */
bool switch_types_set(const uint8_t in[NUM_KEYS]);

/**
 * @brief Return a 64-bit bitmask where bit `i` is set iff key `i` uses the
 *        Type 3 (Magnetic Jade / Raptor HE V2) or Type 9 (Kailh alias)
 *        distance curve LUT. Zero hot-path cost.
 */
uint64_t switch_types_raptor_mask(void);
