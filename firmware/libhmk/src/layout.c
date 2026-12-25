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

#include "layout.h"

#include "actuation_hd.h"
#include "advanced_keys.h"
#include "deferred_actions.h"
#include "eeconfig.h"
#include "hardware/hardware.h"
#include "hid.h"
#include "keycodes.h"
#include "lib/bitmap.h"
#include "matrix.h"
#include "perf_config.h"
#if defined(MAD60HE_V2_RGB_ENABLED) && MAD60HE_V2_RGB_ENABLED
#include "rgb_engine.h"
#endif
#include "wear_leveling.h"
#include "xinput.h"

_Static_assert(NUM_KEYS <= 64, "layout.c uint64_t key masks require NUM_KEYS <= 64");

// Layer mask. Each bit represents whether a layer is active or not.
static uint16_t layer_mask;
static uint8_t default_layer;

/**
 * @brief Get the current layer
 *
 * The current layer is the highest layer that is currently active in the layer
 * mask. If no layers are active, the default layer is returned.
 *
 * @return Current layer (guaranteed `< NUM_LAYERS`)
 */
__attribute__((always_inline)) static inline uint8_t
layout_get_current_layer(void) {
  const uint8_t layer =
      layer_mask ? (uint8_t)(31 - __builtin_clz(layer_mask)) : default_layer;
  return layer < NUM_LAYERS ? layer : 0;
}

__attribute__((always_inline)) static inline void
layout_layer_on(uint8_t layer) {
  if (layer >= NUM_LAYERS)
    return;
  const uint16_t next_mask = (uint16_t)(layer_mask | (uint16_t)(1U << layer));
  if (next_mask != layer_mask) {
    layer_mask = next_mask;
#if defined(MAD60HE_V2_RGB_ENABLED) && MAD60HE_V2_RGB_ENABLED
    rgb_notify_layer_change();
#endif
  }
}

__attribute__((always_inline)) static inline void
layout_layer_off(uint8_t layer) {
  if (layer >= NUM_LAYERS)
    return;
  const uint16_t next_mask = (uint16_t)(layer_mask & (uint16_t)~(1U << layer));
  if (next_mask != layer_mask) {
    layer_mask = next_mask;
#if defined(MAD60HE_V2_RGB_ENABLED) && MAD60HE_V2_RGB_ENABLED
    rgb_notify_layer_change();
#endif
  }
}

/**
 * @brief Lock the current layer
 *
 * This function sets the default layer to the current layer if it is not
 * already set. Otherwise, it sets the default layer to 0.
 *
 * @return None
 */
__attribute__((always_inline)) static inline void layout_layer_lock(void) {
  const uint8_t current_layer = layout_get_current_layer();
  const uint8_t next_default =
      (current_layer == default_layer || current_layer >= NUM_LAYERS)
          ? 0U
          : current_layer;
  if (next_default != default_layer) {
    default_layer = next_default;
#if defined(MAD60HE_V2_RGB_ENABLED) && MAD60HE_V2_RGB_ENABLED
    rgb_notify_layer_change();
#endif
  }
}

/**
 * @brief Get the keycode of a key
 *
 * This function returns the keycode of a key in the current layer. If the key
 * is transparent, the function will search for the highest active layer with a
 * non-transparent keycode.
 *
 * @param current_layer Current layer
 * @param key Key index
 *
 * @return Keycode
 */
HMK_RAMFUNC static uint8_t layout_get_keycode(uint8_t current_layer, uint8_t key) {
  // Find the first active layer with a non-transparent keycode
  for (uint32_t i = (uint32_t)current_layer + 1; i-- > 0;) {
    if (((layer_mask >> i) & 1) == 0)
      // Layer is not active
      continue;

    const uint8_t keycode = CURRENT_PROFILE.keymap[i][key];
    if (keycode != KC_TRANSPARENT)
      return keycode;
  }

  // No keycode found, use the default keycode
  return CURRENT_PROFILE.keymap[default_layer][key];
}

// Only send reports if they changed
static bool should_send_reports;
// Whether the key is disabled by `SP_KEY_LOCK`
static bitmap_t key_disabled[] = MAKE_BITMAP(NUM_KEYS);

// Track whether the key is currently active in the layout engine (32-bit split).
static uint32_t key_press_mask[2];
#if defined(MAD60HE_V2_RGB_ENABLED) && MAD60HE_V2_RGB_ENABLED
// Track physical key press edges so sub-16 ms RT taps always trigger RGB
// reactive fade/ripple effects even when a key is mapped to XInput or locked.
static uint32_t phys_press_mask[2];
#endif
// Store the keycodes of the currently pressed keys. Layer/profile may change so
// we need to remember the keycodes we pressed to release them correctly.
static uint8_t active_keycodes[NUM_KEYS];

// Store the indices of the advanced keys bind to each key. If no advanced key
// is bind to a key, the index is 0. Otherwise, the index is added by 1.
static uint8_t advanced_key_indices[NUM_LAYERS][NUM_KEYS];
// Same as `active_keycodes` but for advanced keys
static uint8_t active_advanced_keys[NUM_KEYS];
static uint32_t active_ak_mask[2];

static void layout_release_active_normal_keys(void) {
  for (uint32_t i = 0; i < NUM_KEYS; i++) {
    if (active_keycodes[i] != KC_NO) {
      layout_unregister((uint8_t)i, active_keycodes[i]);
      active_keycodes[i] = KC_NO;
    }
  }
}

void layout_init(void) { layout_load_advanced_keys(); }

uint8_t layout_get_active_layer(void) { return layout_get_current_layer(); }

bool layout_key_has_advanced(uint8_t layer, uint8_t key) {
  if (layer >= NUM_LAYERS || key >= NUM_KEYS)
    return false;
  return advanced_key_indices[layer][key] != 0U;
}

void layout_reset_state(void) {
  layout_release_active_normal_keys();
  memset(active_advanced_keys, 0, sizeof(active_advanced_keys));
  active_ak_mask[0] = 0U;
  active_ak_mask[1] = 0U;
  key_press_mask[0] = 0U;
  key_press_mask[1] = 0U;
#if defined(MAD60HE_V2_RGB_ENABLED) && MAD60HE_V2_RGB_ENABLED
  phys_press_mask[0] = 0U;
  phys_press_mask[1] = 0U;
#endif
  layer_mask = 0U;
  default_layer = 0U;
  memset(key_disabled, 0, sizeof(key_disabled));
  if (should_send_reports) {
    hid_send_reports();
    should_send_reports = false;
  }
#if defined(MAD60HE_V2_RGB_ENABLED) && MAD60HE_V2_RGB_ENABLED
  rgb_notify_layer_change();
#endif
}

static bool layout_dks_is_multi_action(const dynamic_keystroke_t *dks) {
  uint32_t bound = 0U;
  for (uint32_t j = 0U; j < NUM_DYNAMIC_KEYSTROKE_MAX_BINDINGS; j++) {
    if (dks->keycodes[j] != KC_NO) {
      bound++;
      /* Also treat multi-stage press/tap automation on 1 key as multi-action */
      uint32_t active_stages = 0U;
      for (uint32_t s = 0U; s < 4U; s++) {
        const uint8_t act =
            (uint8_t)(((uint32_t)dks->bitmap[j] >> (s * 2U)) & 3U);
        if (act == DKS_ACTION_PRESS || act == DKS_ACTION_TAP) {
          active_stages++;
        }
      }
      if (active_stages > 1U)
        return true;
    }
  }
  return bound > 1U;
}

void layout_load_advanced_keys(void) {
  advanced_key_init();

  const bool tourney_safe = perf_config_tournament_safe_fast();

  memset(active_advanced_keys, 0, sizeof(active_advanced_keys));
  active_ak_mask[0] = 0U;
  active_ak_mask[1] = 0U;
  memset(advanced_key_indices, 0, sizeof(advanced_key_indices));
  for (uint32_t i = 0; i < NUM_ADVANCED_KEYS; i++) {
    const advanced_key_t *ak = &CURRENT_PROFILE.advanced_keys[i];

    if (ak->type == AK_TYPE_NONE || ak->layer >= NUM_LAYERS ||
        ak->key >= NUM_KEYS)
      continue;

    // P0-T5 Tournament-Safe Lock (CS2 / ESL / Vanguard / FACEIT / osu! legal):
    // Bypass SOCD Null-Bind, Hardware Macros, and multi-action DKS while
    // keeping Rapid Trigger, Continuous RT, 8K, and Hyper-Tachyon 100% active!
    if (tourney_safe) {
      if (ak->type == AK_TYPE_NULL_BIND || ak->type == AK_TYPE_MACRO)
        continue;
      if (ak->type == AK_TYPE_DYNAMIC_KEYSTROKE &&
          layout_dks_is_multi_action(&ak->dynamic_keystroke))
        continue;
    }

    if (ak->type == AK_TYPE_NULL_BIND) {
      if (ak->null_bind.secondary_key >= NUM_KEYS)
        continue;
      // Null Bind advanced keys bind both primary and secondary keys
      advanced_key_indices[ak->layer][ak->key] = (uint8_t)(i + 1);
      advanced_key_indices[ak->layer][ak->null_bind.secondary_key] =
          (uint8_t)(i + 1);
    } else {
      advanced_key_indices[ak->layer][ak->key] = (uint8_t)(i + 1);
    }
  }
}

HMK_RAMFUNC void layout_task(void) {
  static advanced_key_event_t ak_event = {0};
  static uint32_t last_ak_tick = 0U;

  bool has_non_tap_hold_press = false;
  const bool xinput_active =
      eeconfig->options.xinput_enabled && xinput_is_active_fast();
#if defined(MAD60HE_V2_RGB_ENABLED) && MAD60HE_V2_RGB_ENABLED
  const bool tachyon_active = rgb_is_tachyon_active_fast();
#endif

  // O(1) pressed-key bitmask snapshot maintained directly by matrix_scan()
  // (eliminates the 61-key 732-cycle full-board scan loop on every mux step!).
  const uint32_t cur_lo = matrix_pressed_mask[0];
  const uint32_t cur_hi = matrix_pressed_mask[1];

#if defined(MAD60HE_V2_RGB_ENABLED) && MAD60HE_V2_RGB_ENABLED
  if (!tachyon_active) {
    uint32_t rising0 = cur_lo & ~phys_press_mask[0];
    uint32_t rising1 = cur_hi & ~phys_press_mask[1];
    phys_press_mask[0] = cur_lo;
    phys_press_mask[1] = cur_hi;
    while (rising0 != 0U) {
      const uint32_t k = hmk_ctz32(rising0);
      rising0 &= rising0 - 1U;
      rgb_notify_key_press((uint8_t)k);
    }
    while (rising1 != 0U) {
      const uint32_t k = 32U + hmk_ctz32(rising1);
      rising1 &= rising1 - 1U;
      rgb_notify_key_press((uint8_t)k);
    }
  }
#endif

  if (__builtin_expect(xinput_active, 0)) {
    const uint32_t cur_words[2] = {cur_lo, cur_hi};
    for (uint32_t i = 0U; i < NUM_KEYS; i++) {
      const uint32_t word = i >> 5U;
      const uint32_t bit = 1UL << (i & 31U);
      const bool pressed = (cur_words[word] & bit) != 0U;
      const bool last_key_press = (key_press_mask[word] & bit) != 0U;
      const uint8_t current_layer = layout_get_current_layer();

      bool kb_disabled = false;
      if (current_layer == 0U) {
        if (CURRENT_PROFILE.gamepad_buttons[i] != GP_BUTTON_NONE) {
          xinput_process((uint8_t)i);
          if (CURRENT_PROFILE.gamepad_options.gamepad_override)
            kb_disabled = true;
        }
        if (!CURRENT_PROFILE.gamepad_options.keyboard_enabled)
          kb_disabled = true;
        if (bitmap_get(key_disabled, i))
          kb_disabled = true;
      }

      if (pressed && !last_key_press) {
        if (!kb_disabled) {
          const uint8_t keycode = layout_get_keycode(current_layer, (uint8_t)i);
          const uint8_t ak_index = advanced_key_indices[current_layer][i];

          if (ak_index) {
            active_advanced_keys[i] = ak_index;
            active_ak_mask[word] |= bit;
            ak_event = (advanced_key_event_t){
                .type = AK_EVENT_TYPE_PRESS,
                .key = (uint8_t)i,
                .keycode = keycode,
                .ak_index = (uint8_t)(ak_index - 1U),
            };
            advanced_key_process(&ak_event);
            has_non_tap_hold_press |=
                (CURRENT_PROFILE.advanced_keys[ak_index - 1U].type !=
                 AK_TYPE_TAP_HOLD);
          } else {
            active_keycodes[i] = keycode;
            layout_register((uint8_t)i, keycode);
            has_non_tap_hold_press |= (keycode != KC_NO);
          }
          key_press_mask[word] |= bit;
        }
      } else if (!pressed && last_key_press) {
        const uint8_t keycode = active_keycodes[i];
        const uint8_t ak_index = active_advanced_keys[i];

        if (ak_index) {
          active_advanced_keys[i] = 0U;
          active_ak_mask[word] &= ~bit;
          ak_event = (advanced_key_event_t){
              .type = AK_EVENT_TYPE_RELEASE,
              .key = (uint8_t)i,
              .keycode = keycode,
              .ak_index = (uint8_t)(ak_index - 1U),
          };
          advanced_key_process(&ak_event);
        } else {
          active_keycodes[i] = KC_NO;
          layout_unregister((uint8_t)i, keycode);
        }
        key_press_mask[word] &= ~bit;
      } else if (pressed && last_key_press) {
        const uint8_t ak_index = active_advanced_keys[i];
        if (ak_index) {
          ak_event = (advanced_key_event_t){
              .type = AK_EVENT_TYPE_HOLD,
              .key = (uint8_t)i,
              .keycode = active_keycodes[i],
              .ak_index = (uint8_t)(ak_index - 1U),
          };
          advanced_key_process(&ak_event);
        }
      }
    }
  } else {
    // Tier 0 O(1) fast path: 32-bit rbit+clz (zero __ctzdi2 Flash veneer!)
    const uint32_t cur_words[2] = {cur_lo, cur_hi};
    const uint32_t visit_words[2] = {
        (cur_lo ^ key_press_mask[0]) | (cur_lo & active_ak_mask[0]),
        (cur_hi ^ key_press_mask[1]) | (cur_hi & active_ak_mask[1]),
    };

    if ((visit_words[0] | visit_words[1]) != 0U) {
      for (uint32_t word = 0U; word < 2U; word++) {
        uint32_t v = visit_words[word];
        while (v != 0U) {
          const uint32_t b = hmk_ctz32(v);
          const uint32_t bit = 1UL << b;
          const uint32_t i = (word << 5U) | b;
          v &= v - 1U;

          const bool pressed = (cur_words[word] & bit) != 0U;
          const bool last_key_press = (key_press_mask[word] & bit) != 0U;
          const uint8_t current_layer = layout_get_current_layer();

          if (pressed && !last_key_press) {
            if ((current_layer == 0U) && bitmap_get(key_disabled, i))
              continue;

            const uint8_t keycode =
                layout_get_keycode(current_layer, (uint8_t)i);
            const uint8_t ak_index = advanced_key_indices[current_layer][i];

            if (ak_index) {
              active_advanced_keys[i] = ak_index;
              active_ak_mask[word] |= bit;
              ak_event = (advanced_key_event_t){
                  .type = AK_EVENT_TYPE_PRESS,
                  .key = (uint8_t)i,
                  .keycode = keycode,
                  .ak_index = (uint8_t)(ak_index - 1U),
              };
              advanced_key_process(&ak_event);
              has_non_tap_hold_press |=
                  (CURRENT_PROFILE.advanced_keys[ak_index - 1U].type !=
                   AK_TYPE_TAP_HOLD);
            } else {
              active_keycodes[i] = keycode;
              layout_register((uint8_t)i, keycode);
              has_non_tap_hold_press |= (keycode != KC_NO);
            }
            key_press_mask[word] |= bit;
          } else if (!pressed && last_key_press) {
            const uint8_t keycode = active_keycodes[i];
            const uint8_t ak_index = active_advanced_keys[i];

            if (ak_index) {
              active_advanced_keys[i] = 0U;
              active_ak_mask[word] &= ~bit;
              ak_event = (advanced_key_event_t){
                  .type = AK_EVENT_TYPE_RELEASE,
                  .key = (uint8_t)i,
                  .keycode = keycode,
                  .ak_index = (uint8_t)(ak_index - 1U),
              };
              advanced_key_process(&ak_event);
            } else {
              active_keycodes[i] = KC_NO;
              layout_unregister((uint8_t)i, keycode);
            }
            key_press_mask[word] &= ~bit;
          } else if (pressed && last_key_press) {
            const uint8_t ak_index = active_advanced_keys[i];
            if (ak_index) {
              ak_event = (advanced_key_event_t){
                  .type = AK_EVENT_TYPE_HOLD,
                  .key = (uint8_t)i,
                  .keycode = active_keycodes[i],
                  .ak_index = (uint8_t)(ak_index - 1U),
              };
              advanced_key_process(&ak_event);
            }
          }
        }
      }
    }
  }

  const uint32_t now_ms = timer_read_fast();
  if (__builtin_expect(has_non_tap_hold_press || (now_ms != last_ak_tick), 0)) {
    advanced_key_tick(has_non_tap_hold_press);
    last_ak_tick = now_ms;
  }

  // Fix #3: Run deferred_action_process() BEFORE hid_send_reports() so ready
  // deferred actions emit on THIS scan cycle with 0 extra scan delay!
  if (__builtin_expect(deferred_action_has_pending(), 0)) {
    deferred_action_process();
  }

  if (__builtin_expect(should_send_reports, 0)) {
    hid_send_reports();
    should_send_reports = false;
  }
}

/**
 * @brief Set the current profile
 *
 * This function also refreshes the advanced keys, and saves the last
 * non-default profile for profile swapping.
 *
 * @param profile Profile index
 *
 * @return true if successful, false otherwise
 */
bool layout_set_profile(uint8_t profile) {
  if (profile >= NUM_PROFILES)
    return false;
  if (profile == eeconfig->current_profile)
    return true;

  advanced_key_clear();
  layout_release_active_normal_keys();
  memset(active_advanced_keys, 0, sizeof(active_advanced_keys));
  active_ak_mask[0] = 0U;
  active_ak_mask[1] = 0U;
  key_press_mask[0] = 0U;
  key_press_mask[1] = 0U;

  // P1-T7: Flush key-up report immediately so 0xE7 / hotkey profile switch
  // never leaves stuck keys when triggered while idle!
  if (should_send_reports) {
    hid_send_reports();
    should_send_reports = false;
  }

  // P0-T1: Debounced RAM-first write eliminates mid-game Flash stall on Fn+P!
  bool status = EECONFIG_WRITE_DEFERRED(current_profile, &profile);
  if (status && profile != 0)
    status = EECONFIG_WRITE_DEFERRED(last_non_default_profile, &profile);
  layout_load_advanced_keys();
#if defined(MAD60HE_V2_RGB_ENABLED) && MAD60HE_V2_RGB_ENABLED
  rgb_notify_layer_change();
#endif

  return status;
}

HMK_RAMFUNC void layout_register(uint8_t key, uint8_t keycode) {
  if (keycode == KC_NO)
    return;

  switch (keycode) {
  case HID_KEYCODE_RANGE:
    hid_keycode_add(keycode);
    should_send_reports = true;
    break;

  case MOMENTARY_LAYER_RANGE:
    layout_layer_on(MO_GET_LAYER(keycode));
    break;

  case PROFILE_RANGE:
    layout_set_profile(PF_GET_PROFILE(keycode));
    break;

  case SP_KEY_LOCK:
    bitmap_toggle(key_disabled, key);
    break;

  case SP_LAYER_LOCK:
    layout_layer_lock();
    break;

  case SP_PROFILE_SWAP:
    layout_set_profile(
        eeconfig->current_profile ? 0 : eeconfig->last_non_default_profile);
    break;

  case SP_PROFILE_NEXT:
    layout_set_profile((eeconfig->current_profile + 1) % NUM_PROFILES);
    break;

  case SP_BOOT:
#if defined(MAD60HE_V2_RGB_ENABLED) && MAD60HE_V2_RGB_ENABLED
    rgb_flush_pending_saves();
#endif
    actuation_hd_flush_pending_saves();
    perf_config_flush_pending_saves();
    wear_leveling_flush_pending();
    board_enter_bootloader();
    break;

  default:
    break;
  }
}

HMK_RAMFUNC void layout_unregister(uint8_t key, uint8_t keycode) {
  (void)key;
  if (keycode == KC_NO)
    return;

  switch (keycode) {
  case HID_KEYCODE_RANGE:
    hid_keycode_remove(keycode);
    should_send_reports = true;
    break;

  case MOMENTARY_LAYER_RANGE:
    layout_layer_off(MO_GET_LAYER(keycode));
    break;

  default:
    break;
  }
}
