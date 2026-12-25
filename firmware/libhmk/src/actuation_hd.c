/*
 * Zero-Wipe High-Resolution Actuation Persistence ("ACT2", 0.005 mm wire units)
 * for MADLIONS MAD60 HE V2 Ultra (AT32F405RCT7) — LeiifaMLv2.
 */
#include "actuation_hd.h"

#include "crc32.h"
#include "hardware/hardware.h"
#include "matrix.h"

#define ACT2_SAVE_DEBOUNCE_MS 1500U

actuation_hd_packed_t act2_ram[NUM_PROFILES][NUM_KEYS];
bool act2_save_pending_fast = false;
static bool act2_persisted = false;
static uint32_t act2_save_due_ms = 0U;

static actuation_hd_packed_t act2_pack_from_legacy(uint8_t profile,
                                                   uint8_t key) {
  const actuation_t *const leg =
      &eeconfig->profiles[profile].actuation_map[key];
  const uint32_t max_um = (uint32_t)curve_max_um[switch_types_curve_idx(key)];
  uint32_t act_u5 =
      ((uint32_t)leg->actuation_point * max_um + 637U) / 1275U;
  if (act_u5 < 2U)
    act_u5 = 2U;
  else if (act_u5 > ACT2_MAX_UNITS)
    act_u5 = ACT2_MAX_UNITS;

  uint32_t dn_u5 = ((uint32_t)leg->rt_down * max_um + 637U) / 1275U;
  if (leg->rt_down > 0U && dn_u5 == 0U)
    dn_u5 = 1U;
  else if (dn_u5 > ACT2_MAX_UNITS)
    dn_u5 = ACT2_MAX_UNITS;

  uint32_t up_u5 = ((uint32_t)leg->rt_up * max_um + 637U) / 1275U;
  if (leg->rt_up > 0U && up_u5 == 0U)
    up_u5 = 1U;
  else if (up_u5 > ACT2_MAX_UNITS)
    up_u5 = ACT2_MAX_UNITS;

  return ACT2_PACK(act_u5, dn_u5, up_u5, leg->continuous ? 1U : 0U);
}

static void act2_populate_missing_from_legacy(void) {
  for (uint32_t p = 0U; p < NUM_PROFILES; p++) {
    for (uint32_t k = 0U; k < NUM_KEYS; k++) {
      if (!ACT2_VALID(act2_ram[p][k])) {
        act2_ram[p][k] = act2_pack_from_legacy((uint8_t)p, (uint8_t)k);
      }
    }
  }
}

static bool act2_validate_entry(actuation_hd_packed_t raw) {
  const uint16_t act = ACT2_ACT_5UM(raw);
  const uint16_t dn = ACT2_RTDN_5UM(raw);
  const uint16_t up = ACT2_RTUP_5UM(raw);
  return (act >= 2U && act <= ACT2_MAX_UNITS && dn <= ACT2_MAX_UNITS &&
          up <= ACT2_MAX_UNITS);
}

static bool act2_load_from_flash(void) {
  actuation_hd_persist_t rec;
  if (!wear_leveling_read(ACT2_WL_ADDR, &rec, sizeof(rec)))
    return false;
  if (rec.magic != ACT2_PERSIST_MAGIC || rec.version != ACT2_PERSIST_VERSION ||
      rec.flags != 0U || rec.reserved != 0U)
    return false;
  const uint32_t calc = crc32_compute(&rec.version, ACT2_PERSIST_CRC_LEN, 0U);
  if (calc != rec.crc32)
    return false;

  for (uint32_t p = 0U; p < NUM_PROFILES; p++) {
    for (uint32_t k = 0U; k < NUM_KEYS; k++) {
      const actuation_hd_packed_t e = rec.map[p][k];
      if (ACT2_VALID(e)) {
        if (!act2_validate_entry(e))
          return false;
        act2_ram[p][k] = e;
      } else {
        act2_ram[p][k] = 0UL;
      }
    }
  }
  return true;
}

static bool act2_save_now(void) {
  act2_populate_missing_from_legacy();
  actuation_hd_persist_t rec;
  memset(&rec, 0, sizeof(rec));
  rec.magic = ACT2_PERSIST_MAGIC;
  rec.version = ACT2_PERSIST_VERSION;
  memcpy(rec.map, act2_ram, sizeof(rec.map));
  rec.crc32 = crc32_compute(&rec.version, ACT2_PERSIST_CRC_LEN, 0U);
  const bool ok = wear_leveling_write(ACT2_WL_ADDR, &rec, sizeof(rec));
  if (ok) {
    act2_persisted = true;
  }
  return ok;
}

static void act2_schedule_save(void) {
#if defined(__arm__)
  act2_save_pending_fast = true;
  act2_save_due_ms = timer_read_fast();
#else
  if (matrix_has_active_travel_fast()) {
    act2_save_pending_fast = true;
    act2_save_due_ms = timer_read_fast();
  } else {
    (void)act2_save_now();
    act2_save_pending_fast = false;
  }
#endif
}

void actuation_hd_init(void) {
  memset(act2_ram, 0, sizeof(act2_ram));
  act2_save_pending_fast = false;
  act2_persisted = false;
  if (act2_load_from_flash()) {
    act2_persisted = true;
  }
  /* Fresh upgrade from <= v2.14: keep act2_ram zeroed (ACT2_VALID == 0 ->
   * live projection from legacy eeconfig) with ZERO flash write at boot! */
}

void actuation_hd_get_packed(uint8_t profile, uint8_t offset, uint8_t count,
                             actuation_hd_packed_t *out) {
  if (profile >= NUM_PROFILES || offset >= NUM_KEYS || out == NULL)
    return;
  for (uint32_t i = 0U; i < count && (uint32_t)offset + i < NUM_KEYS; i++) {
    const uint8_t k = (uint8_t)(offset + i);
    const actuation_hd_packed_t p = act2_ram[profile][k];
    out[i] = ACT2_VALID(p) ? p : act2_pack_from_legacy(profile, k);
  }
}

bool actuation_hd_set_packed(uint8_t profile, uint8_t offset, uint8_t count,
                             const actuation_hd_packed_t *in) {
  if (profile >= NUM_PROFILES || offset >= NUM_KEYS || count == 0U ||
      (uint32_t)offset + (uint32_t)count > NUM_KEYS || in == NULL)
    return false;

  for (uint32_t i = 0U; i < count; i++) {
    if (!act2_validate_entry(in[i]))
      return false;
  }

  actuation_t legacy_buf[15];
  bool changed = false;
  const uint32_t n_legacy = M_MIN((uint32_t)count, (uint32_t)M_ARRAY_SIZE(legacy_buf));

  for (uint32_t i = 0U; i < count; i++) {
    const uint8_t k = (uint8_t)(offset + i);
    const uint16_t act_u5 = ACT2_ACT_5UM(in[i]);
    const uint16_t dn_u5 = ACT2_RTDN_5UM(in[i]);
    const uint16_t up_u5 = ACT2_RTUP_5UM(in[i]);
    const bool cont = ACT2_CONT(in[i]);
    const actuation_hd_packed_t norm = ACT2_PACK(act_u5, dn_u5, up_u5, cont);

    if (act2_ram[profile][k] != norm) {
      act2_ram[profile][k] = norm;
      changed = true;
    }

    if (i < n_legacy) {
      const uint8_t cidx = switch_types_curve_idx(k);
      uint8_t leg_act = matrix_um_to_u8((uint16_t)(act_u5 * ACT2_UNIT_UM), cidx);
      if (leg_act == 0U)
        leg_act = 1U;
      uint8_t leg_dn = matrix_um_to_u8((uint16_t)(dn_u5 * ACT2_UNIT_UM), cidx);
      if (dn_u5 > 0U && leg_dn == 0U)
        leg_dn = 1U;
      uint8_t leg_up = matrix_um_to_u8((uint16_t)(up_u5 * ACT2_UNIT_UM), cidx);
      if (up_u5 > 0U && leg_up == 0U)
        leg_up = 1U;
      legacy_buf[i] = (actuation_t){
          .actuation_point = leg_act,
          .rt_down = leg_dn,
          .rt_up = leg_up,
          .continuous = cont,
      };
    }
  }

  // Keep legacy eeconfig->actuation_map in sync (deferred RAM-first write)
  if (count <= M_ARRAY_SIZE(legacy_buf)) {
    (void)wear_leveling_write_deferred(
        (uint32_t)offsetof(eeconfig_t, profiles[profile].actuation_map) +
            (uint32_t)offset * (uint32_t)sizeof(actuation_t),
        legacy_buf, (uint32_t)count * (uint32_t)sizeof(actuation_t));
  }

  if (changed || !act2_persisted) {
    act2_schedule_save();
  }
  return true;
}

void actuation_hd_sync_from_legacy(uint8_t profile, uint8_t offset,
                                   uint8_t count) {
  if (profile >= NUM_PROFILES || offset >= NUM_KEYS)
    return;
  for (uint32_t i = 0U; i < count && (uint32_t)offset + i < NUM_KEYS; i++) {
    const uint8_t k = (uint8_t)(offset + i);
    act2_ram[profile][k] =
        act2_persisted ? act2_pack_from_legacy(profile, k) : 0UL;
  }
  if (act2_persisted) {
    act2_schedule_save();
  }
}

void actuation_hd_reset_profile(uint8_t profile) {
  if (profile >= NUM_PROFILES)
    return;
  for (uint32_t k = 0U; k < NUM_KEYS; k++) {
    act2_ram[profile][k] =
        act2_persisted ? act2_pack_from_legacy(profile, (uint8_t)k) : 0UL;
  }
  if (act2_persisted) {
    act2_schedule_save();
  }
}

void actuation_hd_duplicate_profile(uint8_t dst_profile, uint8_t src_profile) {
  if (dst_profile >= NUM_PROFILES || src_profile >= NUM_PROFILES)
    return;
  memcpy(act2_ram[dst_profile], act2_ram[src_profile],
         sizeof(act2_ram[dst_profile]));
  if (act2_persisted) {
    act2_schedule_save();
  }
}

void actuation_hd_on_switch_types_changed(void) {
  /* RT-7: Re-project valid ACT2 entries into legacy eeconfig->actuation_map
   * after 0xED switch-type swap so 0x82 stays 100% consistent with 0xF1. */
  for (uint32_t p = 0U; p < NUM_PROFILES; p++) {
    actuation_t legacy_all[NUM_KEYS];
    bool any = false;
    for (uint32_t k = 0U; k < NUM_KEYS; k++) {
      const actuation_hd_packed_t e = act2_ram[p][k];
      if (ACT2_VALID(e)) {
        const uint8_t cidx = switch_types_curve_idx((uint8_t)k);
        const uint16_t act_u5 = ACT2_ACT_5UM(e);
        const uint16_t dn_u5 = ACT2_RTDN_5UM(e);
        const uint16_t up_u5 = ACT2_RTUP_5UM(e);
        uint8_t leg_act =
            matrix_um_to_u8((uint16_t)(act_u5 * ACT2_UNIT_UM), cidx);
        if (leg_act == 0U)
          leg_act = 1U;
        uint8_t leg_dn =
            matrix_um_to_u8((uint16_t)(dn_u5 * ACT2_UNIT_UM), cidx);
        if (dn_u5 > 0U && leg_dn == 0U)
          leg_dn = 1U;
        uint8_t leg_up =
            matrix_um_to_u8((uint16_t)(up_u5 * ACT2_UNIT_UM), cidx);
        if (up_u5 > 0U && leg_up == 0U)
          leg_up = 1U;
        legacy_all[k] = (actuation_t){
            .actuation_point = leg_act,
            .rt_down = leg_dn,
            .rt_up = leg_up,
            .continuous = ACT2_CONT(e),
        };
        any = true;
      } else {
        legacy_all[k] = eeconfig->profiles[p].actuation_map[k];
      }
    }
    if (any) {
      (void)wear_leveling_write_deferred(
          (uint32_t)offsetof(eeconfig_t, profiles[p].actuation_map), legacy_all,
          sizeof(legacy_all));
    }
  }
}

bool actuation_hd_reset_all(void) {
  memset(act2_ram, 0, sizeof(act2_ram));
  act2_save_pending_fast = false;
  if (act2_persisted) {
    return act2_save_now();
  }
  return true;
}

void actuation_hd_flush_if_due(void) {
  if (!act2_save_pending_fast || matrix_has_active_travel_fast())
    return;
  if (timer_elapsed(act2_save_due_ms) >= ACT2_SAVE_DEBOUNCE_MS) {
    if (act2_save_now()) {
      act2_save_pending_fast = false;
    }
  }
}

void actuation_hd_flush_pending_saves(void) {
  if (act2_save_pending_fast) {
    if (act2_save_now()) {
      act2_save_pending_fast = false;
    }
  }
}
