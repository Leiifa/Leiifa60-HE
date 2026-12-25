/*
 * Onboard performance configuration persistence ("PRF1") for MADLIONS
 * MAD60 HE V2 Ultra (AT32F405RCT7) — LeiifaMLv2 v2.14+.
 *
 * Flash layout inside wear-leveling virtual store (WL_VIRTUAL_SIZE = 8192):
 *   RGB2 : WL_VIRTUAL_SIZE - 512 .. WL_VIRTUAL_SIZE - 261 (7680 .. 7931, 252 B)
 *   IND1 : WL_VIRTUAL_SIZE - 256 .. WL_VIRTUAL_SIZE - 221 (7936 .. 7971,  36 B)
 *   SWT1 : WL_VIRTUAL_SIZE - 192 .. WL_VIRTUAL_SIZE - 121 (8000 .. 8071,  72 B)
 *   PRF1 : WL_VIRTUAL_SIZE - 112 .. WL_VIRTUAL_SIZE -  85 (8080 .. 8107,  28 B)
 *   Free : WL_VIRTUAL_SIZE -  84 .. WL_VIRTUAL_SIZE -   1 (8108 .. 8191,  84 B)
 */
#include "perf_config.h"

#include "advanced_keys.h"
#include "crc32.h"
#include "eeconfig.h"
#include "hardware/analog_api.h"
#include "hid.h"
#include "layout.h"
#include "matrix.h"
#include "wear_leveling.h"

#define PERF_PERSIST_MAGIC   0x50524631UL /* "PRF1" */
#define PERF_PERSIST_VERSION 1U
#define PERF_CONFIG_WL_ADDR  (WL_VIRTUAL_SIZE - 112U)

typedef struct __attribute__((packed, aligned(4))) {
  uint32_t magic;
  uint32_t crc32;
  uint8_t version;
  uint8_t pad[3];
  perf_config_t cfg;
} perf_config_persist_t;

#define PERF_PERSIST_CRC_LEN (sizeof(perf_config_persist_t) - 8U) /* 20 bytes */

_Static_assert(sizeof(perf_config_persist_t) == 28U,
               "perf_config_persist_t must be 4-byte aligned 28 bytes");
_Static_assert(PERF_PERSIST_CRC_LEN == 20U,
               "PRF1 CRC32 must cover version..end (20 bytes)");
_Static_assert(offsetof(perf_config_persist_t, crc32) == 4U,
               "perf_config_persist_t.crc32 must be at offset 4");
_Static_assert(offsetof(perf_config_persist_t, version) == 8U,
               "perf_config_persist_t.version must be at offset 8");
_Static_assert(offsetof(perf_config_persist_t, cfg) == 12U,
               "perf_config_persist_t.cfg must be at offset 12");
_Static_assert(PERF_CONFIG_WL_ADDR == 8080U,
               "PRF1 WL offset must be 8080 (WL_VIRTUAL_SIZE - 112)");
_Static_assert(sizeof(eeconfig_t) <= PERF_CONFIG_WL_ADDR,
               "PRF1 persistent block overlaps eeconfig_t");
_Static_assert((WL_VIRTUAL_SIZE - 192U) + 72U <= PERF_CONFIG_WL_ADDR,
               "PRF1 persistent block overlaps SWT1");
_Static_assert(PERF_CONFIG_WL_ADDR + sizeof(perf_config_persist_t) <=
                   WL_VIRTUAL_SIZE,
               "PRF1 persistent block exceeds WL_VIRTUAL_SIZE");

static perf_config_t perf_cfg_ram;
bool perf_save_pending_fast = false;
#define perf_save_pending perf_save_pending_fast
uint8_t perf_cfg_flags_fast = 0U;
uint32_t perf_prio_mask_lo = 0U;
uint32_t perf_prio_mask_hi = 0U;

static void perf_sync_fast_cache(void) {
  perf_cfg_flags_fast = perf_cfg_ram.flags;
  perf_prio_mask_lo = (uint32_t)(perf_cfg_ram.priority_key_mask & 0xFFFFFFFFULL);
  perf_prio_mask_hi = (uint32_t)(perf_cfg_ram.priority_key_mask >> 32U);
}

static uint32_t perf_count_distinct_prio_muxes(uint64_t prio_mask) {
#if ADC_NUM_MUX_INPUTS > 0
  static const uint16_t mux_mat[1U << ADC_NUM_MUX_SELECT_PINS]
                               [ADC_NUM_MUX_INPUTS] = ADC_MUX_INPUT_MATRIX;
  uint32_t mux_cnt = 0U;
  for (uint32_t m = 0U; m < (1U << ADC_NUM_MUX_SELECT_PINS); m++) {
    for (uint32_t c = 0U; c < ADC_NUM_MUX_INPUTS; c++) {
      const uint16_t key = mux_mat[m][c];
      if (key > 0U && key <= NUM_KEYS &&
          (((prio_mask >> (key - 1U)) & 1ULL) != 0ULL)) {
        mux_cnt++;
        break;
      }
    }
  }
  return mux_cnt;
#else
  (void)prio_mask;
  return 0U;
#endif
}

static bool perf_validate(const perf_config_t *in) {
  if (in == NULL)
    return false;
  if ((in->flags & (uint8_t)~PERF_FLAG_VALID_MASK) != 0U)
    return false;
  for (uint32_t i = 0U; i < M_ARRAY_SIZE(in->reserved); i++) {
    if (in->reserved[i] != 0U)
      return false;
  }
  const uint64_t masked = in->priority_key_mask & PERF_KEY_VALID_MASK;
  if ((uint32_t)__builtin_popcountll(masked) > PERF_MAX_PRIORITY_KEYS)
    return false;
  if (perf_count_distinct_prio_muxes(masked) > PERF_MAX_PRIORITY_MUXES)
    return false;
  return true;
}

static void perf_set_defaults_ram(void) {
  memset(&perf_cfg_ram, 0, sizeof(perf_cfg_ram));
  perf_sync_fast_cache();
}

static bool perf_load_from_flash(void) {
  perf_config_persist_t rec;
  if (!wear_leveling_read(PERF_CONFIG_WL_ADDR, &rec, sizeof(rec)))
    return false;
  if (rec.magic != PERF_PERSIST_MAGIC || rec.version != PERF_PERSIST_VERSION)
    return false;
  const uint32_t calc = crc32_compute(&rec.version, PERF_PERSIST_CRC_LEN, 0U);
  if (calc != rec.crc32)
    return false;
  if (!perf_validate(&rec.cfg))
    return false;
  perf_cfg_ram = rec.cfg;
  perf_cfg_ram.priority_key_mask &= PERF_KEY_VALID_MASK;
  perf_sync_fast_cache();
  return true;
}

static bool perf_save_now(void) {
  perf_config_persist_t rec;
  memset(&rec, 0, sizeof(rec));
  rec.magic = PERF_PERSIST_MAGIC;
  rec.version = PERF_PERSIST_VERSION;
  rec.cfg = perf_cfg_ram;
  rec.cfg.priority_key_mask &= PERF_KEY_VALID_MASK;
  rec.crc32 = crc32_compute(&rec.version, PERF_PERSIST_CRC_LEN, 0U);
  return wear_leveling_write(PERF_CONFIG_WL_ADDR, &rec, sizeof(rec));
}

void perf_config_init(void) {
  perf_save_pending = false;
  perf_set_defaults_ram();
  if (!perf_load_from_flash()) {
    /* Upgrade from <= v2.13: keep defaults in RAM with zero flash write */
    perf_set_defaults_ram();
  }
}

bool perf_config_reset(void) {
  const bool prev_tourney = perf_config_tournament_safe_fast();
  perf_save_pending = false;
  perf_set_defaults_ram();
  if (prev_tourney) {
    advanced_key_clear();
    layout_load_advanced_keys();
    hid_send_reports();
  }
  matrix_on_perf_config_changed();
  analog_refresh_scan_plan();
  return perf_save_now();
}

void perf_config_get(perf_config_t *out) {
  if (out == NULL)
    return;
  *out = perf_cfg_ram;
}

bool perf_config_set(const perf_config_t *in) {
  if (!perf_validate(in))
    return false;

  const uint64_t masked = in->priority_key_mask & PERF_KEY_VALID_MASK;
  const bool prev_tourney = perf_config_tournament_safe_fast();
  const bool next_tourney = (in->flags & PERF_FLAG_TOURNAMENT_SAFE) != 0U;
  const bool changed =
      (perf_cfg_ram.flags != in->flags) ||
      (perf_cfg_ram.priority_key_mask != masked);

  perf_cfg_ram.flags = in->flags;
  memset(perf_cfg_ram.reserved, 0, sizeof(perf_cfg_ram.reserved));
  perf_cfg_ram.priority_key_mask = masked;
  perf_sync_fast_cache();

  if (!changed)
    return true;

  if (prev_tourney != next_tourney) {
    advanced_key_clear();
    layout_load_advanced_keys();
    hid_send_reports();
  }
  matrix_on_perf_config_changed();
  analog_refresh_scan_plan();

  if (matrix_has_active_travel()) {
    perf_save_pending = true;
    return true;
  }

  perf_save_pending = false;
  return perf_save_now();
}

void perf_config_flush_if_due(void) {
  if (perf_save_pending && !matrix_has_active_travel()) {
    perf_save_pending = false;
    (void)perf_save_now();
  }
}

void perf_config_flush_pending_saves(void) {
  if (perf_save_pending) {
    perf_save_pending = false;
    (void)perf_save_now();
  }
}

uint8_t perf_config_get_flags(void) { return perf_cfg_ram.flags; }

bool perf_config_anti_touch(void) {
  return (perf_cfg_ram.flags & PERF_FLAG_ANTI_TOUCH) != 0U;
}

bool perf_config_hyper_tachyon(void) {
  return (perf_cfg_ram.flags & PERF_FLAG_HYPER_TACHYON) != 0U;
}

bool perf_config_tournament_safe(void) {
  return (perf_cfg_ram.flags & PERF_FLAG_TOURNAMENT_SAFE) != 0U;
}

uint64_t perf_config_priority_mask(void) {
  return perf_cfg_ram.priority_key_mask;
}
