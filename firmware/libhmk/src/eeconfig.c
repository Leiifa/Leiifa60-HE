/*
 * This program is free software: you can redistribute it and/or modify it under
 * the terms of the GNU General Public License as published by the Free Software
 * Foundation, either version 3 of the License, or (at your option) any later
 * version.
 *
 * This program is distributed in the hope that it will be useful, but WITHOUT
 * ANY WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS
 * FOR A PARTICULAR PURPOSE. See the GNU General Public License for more
 * details.
 *
 * You should have received a copy of the GNU General Public License along with
 * this program. If not, see <https://www.gnu.org/licenses/>.
 */

#include "eeconfig.h"

#include "keycodes.h"
#include "migration.h"

const eeconfig_t *eeconfig;

// Default configuration values (all read-only in Flash; zero .data footprint)
static const eeconfig_options_t default_options = DEFAULT_OPTIONS;
static const eeconfig_calibration_t default_calibration = DEFAULT_CALIBRATION;
static const uint8_t default_keymaps[NUM_PROFILES][NUM_LAYERS][NUM_KEYS] =
    DEFAULT_KEYMAPS;
static const macro_node_t default_macro = {
    .keycode = KC_NO,
    .action = MACRO_ACTION_NONE,
    .delay = 0,
    .next = MACRO_NODE_NONE,
};
static const gamepad_options_t default_gamepad_options =
    DEFAULT_GAMEPAD_OPTIONS;

_Static_assert(sizeof(((eeconfig_profile_t *)0)->keymap) +
                   sizeof(((eeconfig_profile_t *)0)->actuation_map) +
                   sizeof(((eeconfig_profile_t *)0)->advanced_keys) +
                   sizeof(((eeconfig_profile_t *)0)->macros) +
                   sizeof(((eeconfig_profile_t *)0)->gamepad_buttons) +
                   sizeof(((eeconfig_profile_t *)0)->gamepad_options) +
                   sizeof(((eeconfig_profile_t *)0)->tick_rate) ==
               sizeof(eeconfig_profile_t),
               "eeconfig_write_default_profile must cover every profile field");

static bool eeconfig_write_zero_range(uint32_t base_addr, uint32_t total_len) {
  static const uint8_t zeros[64] = {0};
  uint32_t off = 0U;
  while (off < total_len) {
    const uint32_t chunk = M_MIN(total_len - off, (uint32_t)sizeof(zeros));
    if (!wear_leveling_write(base_addr + off, zeros, chunk))
      return false;
    off += chunk;
  }
  return true;
}

static bool eeconfig_write_default_profile(uint8_t profile) {
  if (profile >= NUM_PROFILES)
    return false;

  bool status = true;
  status &= EECONFIG_WRITE(profiles[profile].keymap, default_keymaps[profile]);

  // Write actuation_map in small stack chunks (64 B) instead of keeping a
  // 1,455 B default_profile copy in .data RAM + Flash.
  {
    actuation_t act_chunk[16];
    for (uint32_t i = 0U; i < M_ARRAY_SIZE(act_chunk); i++) {
      act_chunk[i] = (actuation_t){
          .actuation_point = DEFAULT_ACTUATION_POINT,
          .rt_down = 0U,
          .rt_up = 0U,
          .continuous = false,
      };
    }
    const uint32_t act_base =
        (uint32_t)offsetof(eeconfig_t, profiles[profile].actuation_map);
    uint32_t idx = 0U;
    while (idx < NUM_KEYS) {
      const uint32_t n =
          M_MIN((uint32_t)NUM_KEYS - idx, (uint32_t)M_ARRAY_SIZE(act_chunk));
      status &= wear_leveling_write(act_base + idx * (uint32_t)sizeof(actuation_t),
                                    act_chunk, n * (uint32_t)sizeof(actuation_t));
      idx += n;
    }
  }

  status &= eeconfig_write_zero_range(
      (uint32_t)offsetof(eeconfig_t, profiles[profile].advanced_keys),
      (uint32_t)sizeof(eeconfig->profiles[profile].advanced_keys));

  {
    macro_node_t macro_chunk[16];
    for (uint32_t i = 0U; i < M_ARRAY_SIZE(macro_chunk); i++)
      macro_chunk[i] = default_macro;
    const uint32_t macro_base =
        (uint32_t)offsetof(eeconfig_t, profiles[profile].macros);
    uint32_t idx = 0U;
    while (idx < NUM_MACRO_NODES) {
      const uint32_t n = M_MIN((uint32_t)NUM_MACRO_NODES - idx,
                               (uint32_t)M_ARRAY_SIZE(macro_chunk));
      status &=
          wear_leveling_write(macro_base + idx * (uint32_t)sizeof(macro_node_t),
                              macro_chunk, n * (uint32_t)sizeof(macro_node_t));
      idx += n;
    }
  }

  status &= eeconfig_write_zero_range(
      (uint32_t)offsetof(eeconfig_t, profiles[profile].gamepad_buttons),
      (uint32_t)sizeof(eeconfig->profiles[profile].gamepad_buttons));

  status &= EECONFIG_WRITE(profiles[profile].gamepad_options,
                           &default_gamepad_options);
  {
    const uint8_t tick_rate = DEFAULT_TICK_RATE;
    status &= EECONFIG_WRITE(profiles[profile].tick_rate, &tick_rate);
  }

  return status;
}

static bool eeconfig_is_latest_version(void) {
  return eeconfig->magic_start == EECONFIG_MAGIC_START &&
         eeconfig->magic_end == EECONFIG_MAGIC_END &&
         eeconfig->version == EECONFIG_VERSION;
}

void eeconfig_init(void) {
  eeconfig = (const eeconfig_t *)wl_cache;
  if (!eeconfig_is_latest_version() && !migration_try_migrate()) {
    eeconfig_reset();
    return;
  }

  // Sanitize profile indices so corrupt flash bytes can never index past
  // eeconfig->profiles[] into unmapped SRAM (HardFault guard).
  if (eeconfig->current_profile >= NUM_PROFILES) {
    const uint8_t safe_profile = 0U;
    (void)EECONFIG_WRITE(current_profile, &safe_profile);
  }
  if (eeconfig->last_non_default_profile >= NUM_PROFILES) {
    const uint8_t safe_last = (uint8_t)M_MIN(1, NUM_PROFILES - 1);
    (void)EECONFIG_WRITE(last_non_default_profile, &safe_last);
  }
}

// Helper macro for writing rvalue
#define EECONFIG_WRITE_LOCAL(field, value)                                     \
  do {                                                                         \
    typeof(((eeconfig_t *)0)->field) _value = value;                           \
    status &= EECONFIG_WRITE(field, &_value);                                  \
  } while (0)

bool eeconfig_reset(void) {
  uint16_t bottom_out_threshold[NUM_KEYS] = {0};

  // We must not perform any action here that requires reading from
  // the configuration as it may be in an invalid state.
  bool status = true;
  EECONFIG_WRITE_LOCAL(magic_start, EECONFIG_MAGIC_START);
  EECONFIG_WRITE_LOCAL(version, EECONFIG_VERSION);
  status &= EECONFIG_WRITE(calibration, &default_calibration);
  status &= EECONFIG_WRITE(bottom_out_threshold, bottom_out_threshold);
  status &= EECONFIG_WRITE(options, &default_options);
  EECONFIG_WRITE_LOCAL(current_profile, 0);
  EECONFIG_WRITE_LOCAL(last_non_default_profile, M_MIN(1, NUM_PROFILES - 1));
  for (uint32_t i = 0; i < NUM_PROFILES; i++)
    status &= eeconfig_write_default_profile(i);
  EECONFIG_WRITE_LOCAL(magic_end, EECONFIG_MAGIC_END);

  return status;
}

#undef EECONFIG_WRITE_LOCAL

bool eeconfig_reset_profile(uint8_t profile) {
  if (profile >= NUM_PROFILES)
    return false;

  return eeconfig_write_default_profile(profile);
}
