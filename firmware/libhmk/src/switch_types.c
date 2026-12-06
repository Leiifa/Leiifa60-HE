/*
 * Onboard per-key physical switch type persistence ("SWT1") for MADLIONS
 * MAD60 HE V2 Ultra (AT32F405RCT7) — Custom Firmware v2.10+.
 *
 * Stored in a dedicated, 4-byte-aligned wear-leveling slice ("SWT1") strictly
 * after eeconfig_t, RGB2 (WL_VIRTUAL_SIZE - 512), and IND1 (WL_VIRTUAL_SIZE - 256):
 *   RGB2 : WL_VIRTUAL_SIZE - 512 .. WL_VIRTUAL_SIZE - 261 (7680 .. 7931, 252 B)
 *   IND1 : WL_VIRTUAL_SIZE - 256 .. WL_VIRTUAL_SIZE - 221 (7936 .. 7971,  36 B)
 *   SWT1 : WL_VIRTUAL_SIZE - 192 .. WL_VIRTUAL_SIZE - 121 (8000 .. 8071,  72 B)
 *   Free : WL_VIRTUAL_SIZE - 120 .. WL_VIRTUAL_SIZE - 1   (8072 .. 8191, 120 B)
 *
 * Updating SWT1 writes only the changed bytes via wear_leveling_write(), never
 * erasing or disturbing profiles, calibration, RGB2, or IND1.
 */
#include "switch_types.h"

#include "crc32.h"
#include "eeconfig.h"
#include "wear_leveling.h"

#define SWITCH_TYPES_PERSIST_MAGIC   0x53575431UL /* "SWT1" */
#define SWITCH_TYPES_PERSIST_VERSION 1U
#define SWITCH_TYPES_WL_ADDR         (WL_VIRTUAL_SIZE - 192U)

typedef struct __attribute__((packed, aligned(4))) {
  uint32_t magic;
  uint32_t crc32;
  uint8_t version;
  uint8_t switch_types[NUM_KEYS];
  uint8_t pad[2];
} switch_types_persist_t;

#define SWITCH_TYPES_CRC_LEN (1U + (uint32_t)NUM_KEYS)

_Static_assert(NUM_KEYS == 61U, "MAD60 HE V2 switch_types expects 61 keys");
_Static_assert(sizeof(switch_types_persist_t) == 72U,
               "switch_types_persist_t must be 4-byte aligned 72 bytes");
_Static_assert(offsetof(switch_types_persist_t, crc32) == 4U,
               "switch_types_persist_t crc32 must be at offset 4");
_Static_assert(offsetof(switch_types_persist_t, version) == 8U,
               "switch_types_persist_t version must be at offset 8");
_Static_assert(offsetof(switch_types_persist_t, switch_types) == 9U,
               "switch_types_persist_t switch_types must be at offset 9");
_Static_assert(sizeof(eeconfig_t) <= SWITCH_TYPES_WL_ADDR,
               "SWT1 persistent block overlaps eeconfig_t");
_Static_assert((WL_VIRTUAL_SIZE - 256U) + 36U <= SWITCH_TYPES_WL_ADDR,
               "SWT1 persistent block overlaps IND1");
_Static_assert(SWITCH_TYPES_WL_ADDR + sizeof(switch_types_persist_t) <=
                   WL_VIRTUAL_SIZE,
               "SWT1 persistent block exceeds WL_VIRTUAL_SIZE");

static uint8_t switch_types_ram[NUM_KEYS];
static uint64_t raptor_curve_mask = 0ULL;

static void switch_types_rebuild_curve_mask(void) {
  uint64_t mask = 0ULL;
  for (uint32_t i = 0U; i < NUM_KEYS; i++) {
    if (switch_types_ram[i] == 3U || switch_types_ram[i] == 9U) {
      mask |= (1ULL << i);
    }
  }
  raptor_curve_mask = mask;
}

static inline uint8_t switch_type_sanitize(uint8_t id) {
  return (id >= SWITCH_TYPE_MIN && id <= SWITCH_TYPE_MAX)
             ? id
             : (uint8_t)SWITCH_TYPE_DEFAULT;
}

static void switch_types_set_defaults_ram(void) {
  memset(switch_types_ram, (int)SWITCH_TYPE_DEFAULT, sizeof(switch_types_ram));
}

static bool switch_types_load_from_flash(void) {
  switch_types_persist_t rec;
  if (!wear_leveling_read(SWITCH_TYPES_WL_ADDR, &rec, sizeof(rec)))
    return false;
  if (rec.magic != SWITCH_TYPES_PERSIST_MAGIC ||
      rec.version != SWITCH_TYPES_PERSIST_VERSION)
    return false;
  const uint32_t calc = crc32_compute(&rec.version, SWITCH_TYPES_CRC_LEN, 0U);
  if (calc != rec.crc32)
    return false;
  for (uint32_t i = 0U; i < NUM_KEYS; i++) {
    switch_types_ram[i] = switch_type_sanitize(rec.switch_types[i]);
  }
  return true;
}

static bool switch_types_save_now(void) {
  switch_types_persist_t rec;
  memset(&rec, 0, sizeof(rec));
  rec.magic = SWITCH_TYPES_PERSIST_MAGIC;
  rec.version = SWITCH_TYPES_PERSIST_VERSION;
  memcpy(rec.switch_types, switch_types_ram, sizeof(rec.switch_types));
  rec.crc32 = crc32_compute(&rec.version, SWITCH_TYPES_CRC_LEN, 0U);
  return wear_leveling_write(SWITCH_TYPES_WL_ADDR, &rec, sizeof(rec));
}

void switch_types_init(void) {
  switch_types_set_defaults_ram();
  if (!switch_types_load_from_flash()) {
    /* Fresh upgrade from <= v2.09: keep default [4; 61] in RAM with zero flash write */
    switch_types_set_defaults_ram();
  }
  switch_types_rebuild_curve_mask();
}

bool switch_types_reset(void) {
  switch_types_set_defaults_ram();
  switch_types_rebuild_curve_mask();
  return switch_types_save_now();
}

void switch_types_get(uint8_t out[NUM_KEYS]) {
  if (out == NULL)
    return;
  memcpy(out, switch_types_ram, sizeof(switch_types_ram));
}

bool switch_types_set(const uint8_t in[NUM_KEYS]) {
  if (in == NULL)
    return false;
  uint8_t next[NUM_KEYS];
  for (uint32_t i = 0U; i < NUM_KEYS; i++) {
    next[i] = switch_type_sanitize(in[i]);
  }
  memcpy(switch_types_ram, next, sizeof(switch_types_ram));
  switch_types_rebuild_curve_mask();
  return switch_types_save_now();
}

uint64_t switch_types_raptor_mask(void) { return raptor_curve_mask; }
