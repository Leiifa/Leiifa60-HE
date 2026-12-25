/*
 * Zero-Wipe High-Resolution Actuation Persistence ("ACT2", 0.005 mm wire units,
 * exact integer superset of 0.01 mm) for MADLIONS MAD60 HE V2 Ultra.
 *
 * Stored in the unused wear-leveling gap strictly between eeconfig_t (0..5959)
 * and RGB2 (7680..7931), keeping eeconfig_t frozen at version 0x0105 (zero wipe).
 */
#pragma once

#include "common.h"
#include "distance.h"
#include "eeconfig.h"
#include "switch_types.h"
#include "wear_leveling.h"

#define ACT2_PERSIST_MAGIC   0x41435432UL /* "ACT2" */
#define ACT2_PERSIST_VERSION 1U
#define ACT2_WL_ADDR         (WL_VIRTUAL_SIZE - 1536U) /* 6656 */
#define ACT2_UNIT_UM         5U   /* 1 unit = 5 um = 0.005 mm */
#define ACT2_MAX_UNITS       800U /* 4.000 mm */

// Exact 32-bit little-endian wire & flash encoding (4 bytes/key):
//   bits  0..9  : act_5um     (2..800 -> 0.010..4.000 mm, step 0.005 mm)
//   bits 10..19 : rt_down_5um (0..800 -> 0 = RT disabled, else 0.005..4.000 mm)
//   bits 20..29 : rt_up_5um   (0..800 -> 0 = mirror rt_down, else 0.005..4.000 mm)
//   bit  30     : continuous  (0/1)
//   bit  31     : valid       (1 = active ACT2 entry; 0 = live fallback to eeconfig)
typedef uint32_t actuation_hd_packed_t;

#define ACT2_PACK(act, dn, up, cont)                                           \
  ((uint32_t)(((uint32_t)(act) & 0x3FFU) |                                     \
              (((uint32_t)(dn) & 0x3FFU) << 10U) |                             \
              (((uint32_t)(up) & 0x3FFU) << 20U) |                             \
              ((cont) ? (1UL << 30U) : 0UL) | (1UL << 31U)))

#define ACT2_ACT_5UM(p)  ((uint16_t)((p) & 0x3FFU))
#define ACT2_RTDN_5UM(p) ((uint16_t)(((p) >> 10U) & 0x3FFU))
#define ACT2_RTUP_5UM(p) ((uint16_t)(((p) >> 20U) & 0x3FFU))
#define ACT2_CONT(p)     ((((p) >> 30U) & 1U) != 0U)
#define ACT2_VALID(p)    ((((p) >> 31U) & 1U) != 0U)

typedef struct __attribute__((packed, aligned(4))) {
  uint32_t magic;                                    // offset 0
  uint32_t crc32;                                    // offset 4 (covers version..end = 980 B)
  uint8_t version;                                   // offset 8 (= 1)
  uint8_t flags;                                     // offset 9 (reserved = 0)
  uint16_t reserved;                                 // offset 10 (= 0)
  actuation_hd_packed_t map[NUM_PROFILES][NUM_KEYS]; // offset 12 (4 * 61 * 4 = 976 B)
} actuation_hd_persist_t;

#define ACT2_PERSIST_CRC_LEN (sizeof(actuation_hd_persist_t) - 8U) /* 980 B */

_Static_assert(sizeof(actuation_hd_persist_t) == 988U,
               "ACT2 must be exactly 988 bytes");
_Static_assert(offsetof(actuation_hd_persist_t, crc32) == 4U,
               "ACT2 crc32 must be at offset 4");
_Static_assert(offsetof(actuation_hd_persist_t, version) == 8U,
               "ACT2 version must be at offset 8");
_Static_assert(offsetof(actuation_hd_persist_t, map) == 12U,
               "ACT2 map must be at offset 12");
_Static_assert(sizeof(eeconfig_t) <= ACT2_WL_ADDR,
               "ACT2 overlaps eeconfig_t");
_Static_assert(ACT2_WL_ADDR + sizeof(actuation_hd_persist_t) <=
                   (WL_VIRTUAL_SIZE - 512U),
               "ACT2 overlaps RGB2");

typedef struct {
  uint16_t act_um;
  uint16_t rt_down_um;
  uint16_t rt_up_um;
  bool continuous;
} actuation_hd_um_t;

extern actuation_hd_packed_t act2_ram[NUM_PROFILES][NUM_KEYS];
extern bool act2_save_pending_fast;

__attribute__((always_inline)) static inline bool
actuation_hd_has_pending_save_fast(void) {
  return act2_save_pending_fast;
}

/**
 * @brief Zero-veneer SRAM fast decoder: reads ACT2 if valid (bit 31 set),
 *        otherwise projects legacy eeconfig actuation_map into exact microns.
 */
__attribute__((always_inline)) static inline actuation_hd_um_t
actuation_hd_get_um(uint8_t profile, uint8_t key) {
  const actuation_hd_packed_t p = act2_ram[profile][key];
  if (__builtin_expect(ACT2_VALID(p), 1)) {
    const uint16_t act = (uint16_t)(ACT2_ACT_5UM(p) * ACT2_UNIT_UM);
    const uint16_t dn = (uint16_t)(ACT2_RTDN_5UM(p) * ACT2_UNIT_UM);
    const uint16_t up = (uint16_t)(ACT2_RTUP_5UM(p) * ACT2_UNIT_UM);
    return (actuation_hd_um_t){
        .act_um = (act >= 10U) ? act : 10U,
        .rt_down_um = dn,
        .rt_up_um = up,
        .continuous = ACT2_CONT(p),
    };
  }
  const actuation_t *const leg = &eeconfig->profiles[profile].actuation_map[key];
  const uint8_t cidx = switch_types_curve_idx(key);
  const uint16_t act = matrix_u8_to_um(leg->actuation_point, cidx);
  return (actuation_hd_um_t){
      .act_um = (act >= 10U) ? act : 10U,
      .rt_down_um = matrix_u8_to_um(leg->rt_down, cidx),
      .rt_up_um = matrix_u8_to_um(leg->rt_up, cidx),
      .continuous = leg->continuous ? true : false,
  };
}

void actuation_hd_init(void);
void actuation_hd_get_packed(uint8_t profile, uint8_t offset, uint8_t count,
                             actuation_hd_packed_t *out);
bool actuation_hd_set_packed(uint8_t profile, uint8_t offset, uint8_t count,
                             const actuation_hd_packed_t *in);
__attribute__((always_inline)) static inline void
actuation_hd_get(uint8_t profile, uint8_t offset, actuation_hd_packed_t *out,
                 uint8_t count) {
  actuation_hd_get_packed(profile, offset, count, out);
}
__attribute__((always_inline)) static inline bool
actuation_hd_set(uint8_t profile, uint8_t offset,
                 const actuation_hd_packed_t *in, uint8_t count) {
  return actuation_hd_set_packed(profile, offset, count, in);
}
void actuation_hd_sync_from_legacy(uint8_t profile, uint8_t offset,
                                   uint8_t count);
void actuation_hd_reset_profile(uint8_t profile);
void actuation_hd_duplicate_profile(uint8_t dst_profile, uint8_t src_profile);
void actuation_hd_on_switch_types_changed(void);
bool actuation_hd_reset_all(void);
void actuation_hd_flush_if_due(void);
void actuation_hd_flush_pending_saves(void);
