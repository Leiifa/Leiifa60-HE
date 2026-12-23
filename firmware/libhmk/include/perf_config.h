/*
 * Onboard performance configuration persistence ("PRF1") for MADLIONS
 * MAD60 HE V2 Ultra (AT32F405RCT7) — LeiifaMLv2 v2.14+.
 *
 * Shared wire contract (Raw HID 0xEF GET / 0xF0 SET):
 *   Byte 0:     command_id (0xEF or 0xF0)
 *   Byte 1:     flags (bit 0 = ANTI_TOUCH, bit 1 = HYPER_TACHYON, mask 0x03)
 *   Bytes 2..8: reserved (7 zero bytes)
 *   Bytes 9..16: priority_key_mask (u64 LE, bits 0..60, max 8 bits set)
 */
#pragma once

#include "common.h"

#define PERF_FLAG_ANTI_TOUCH    (1U << 0)
#define PERF_FLAG_HYPER_TACHYON (1U << 1)
#define PERF_FLAG_VALID_MASK    (PERF_FLAG_ANTI_TOUCH | PERF_FLAG_HYPER_TACHYON)
#define PERF_MAX_PRIORITY_KEYS  8U

#if NUM_KEYS >= 64
#define PERF_KEY_VALID_MASK (~0ULL)
#else
#define PERF_KEY_VALID_MASK ((1ULL << NUM_KEYS) - 1ULL)
#endif

typedef struct __attribute__((packed)) {
  uint8_t flags;
  uint8_t reserved[7];
  uint64_t priority_key_mask;
} perf_config_t;

_Static_assert(sizeof(perf_config_t) == 16U,
               "perf_config_t must be exactly 16 bytes packed");
_Static_assert(offsetof(perf_config_t, flags) == 0U,
               "perf_config_t.flags must be at offset 0");
_Static_assert(offsetof(perf_config_t, reserved) == 1U,
               "perf_config_t.reserved must be at offset 1");
_Static_assert(offsetof(perf_config_t, priority_key_mask) == 8U,
               "perf_config_t.priority_key_mask must be at offset 8");

/**
 * @brief Load persisted PRF1 config from wear-leveling flash (or default to
 *        all zeros in RAM with zero flash write on upgrade from <= v2.13).
 */
void perf_config_init(void);

/**
 * @brief Reset PRF1 config to defaults and persist immediately.
 */
bool perf_config_reset(void);

/**
 * @brief Copy current PRF1 configuration into `out`.
 */
void perf_config_get(perf_config_t *out);

/**
 * @brief Validate, apply in RAM, notify matrix/analog, and persist (deferred
 *        while matrix_has_active_travel() is true to prevent mid-game stalls).
 */
bool perf_config_set(const perf_config_t *in);

/**
 * @brief Flush deferred PRF1 flash write when keyboard is idle.
 */
void perf_config_flush_if_due(void);

/**
 * @brief Force-flush any deferred PRF1 flash write immediately (suspend/reboot).
 */
void perf_config_flush_pending_saves(void);

/**
 * @brief Fast RAM getters for hot paths.
 */
uint8_t perf_config_get_flags(void);
bool perf_config_anti_touch(void);
bool perf_config_hyper_tachyon(void);
uint64_t perf_config_priority_mask(void);
