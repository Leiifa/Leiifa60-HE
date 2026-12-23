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
static uint8_t layout_get_keycode(uint8_t current_layer, uint8_t key) {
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

// Track whether the key is currently active in the layout engine.
static uint64_t key_press_mask;
#if defined(MAD60HE_V2_RGB_ENABLED) && MAD60HE_V2_RGB_ENABLED
// Track physical key press edges so sub-16 ms RT taps always trigger RGB
// reactive fade/ripple effects even when a key is mapped to XInput or locked.
static uint64_t phys_press_mask;
#endif
// Store the keycodes of the currently pressed keys. Layer/profile may change so
// we need to remember the keycodes we pressed to release them correctly.
static uint8_t active_keycodes[NUM_KEYS];

// Store the indices of the advanced keys bind to each key. If no advanced key
// is bind to a key, the index is 0. Otherwise, the index is added by 1.
static uint8_t advanced_key_indices[NUM_LAYERS][NUM_KEYS];
// Same as `active_keycodes` but for advanced keys
static uint8_t active_advanced_keys[NUM_KEYS];
static uint64_t active_ak_mask;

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
  active_ak_mask = 0ULL;
  key_press_mask = 0ULL;
#if defined(MAD60HE_V2_RGB_ENABLED) && MAD60HE_V2_RGB_ENABLED
  phys_press_mask = 0ULL;
#endif
  layer_mask = 0U;
  default_layer = 0U;
  memset(key_disabled, 0, sizeof(key_disabled));
#if defined(MAD60HE_V2_RGB_ENABLED) && MAD60HE_V2_RGB_ENABLED
  rgb_notify_layer_change();
#endif
}

void layout_load_advanced_keys(void) {
  advanced_key_init();

  memset(active_advanced_keys, 0, sizeof(active_advanced_keys));
  active_ak_mask = 0ULL;
  memset(advanced_key_indices, 0, sizeof(advanced_key_indices));
  for (uint32_t i = 0; i < NUM_ADVANCED_KEYS; i++) {
    const advanced_key_t *ak = &CURRENT_PROFILE.advanced_keys[i];

    if (ak->type == AK_TYPE_NONE || ak->layer >= NUM_LAYERS ||
        ak->key >= NUM_KEYS)
      continue;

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

__attribute__((section(".ramfunc"), optimize("O2"))) void layout_task(void) {
  static advanced_key_event_t ak_event = {0};
  static uint32_t last_ak_tick = 0;

  bool has_non_tap_hold_press = false;
  const bool xinput_active =
      eeconfig->options.xinput_enabled && xinput_is_active();
#if defined(MAD60HE_V2_RGB_ENABLED) && MAD60HE_V2_RGB_ENABLED
  const bool tachyon_active = rgb_is_tachyon_active();
#endif

  // Build 64-bit pressed snapshot once for fast change detection.
  uint64_t cur_pressed_mask = 0ULL;
  for (uint32_t i = 0; i < NUM_KEYS; i++) {
    if (key_matrix[i].is_pressed) {
      cur_pressed_mask |= (1ULL << i);
    }
  }

#if defined(MAD60HE_V2_RGB_ENABLED) && MAD60HE_V2_RGB_ENABLED
  if (!tachyon_active) {
    uint64_t rising = cur_pressed_mask & ~phys_press_mask;
    phys_press_mask = cur_pressed_mask;
    while (rising != 0ULL) {
      const uint32_t k = (uint32_t)__builtin_ctzll(rising);
      rising &= rising - 1ULL;
      rgb_notify_key_press((uint8_t)k);
    }
  }
#endif

  if (xinput_active) {
    for (uint32_t i = 0; i < NUM_KEYS; i++) {
      const uint64_t bit = (1ULL << i);
      const bool pressed = (cur_pressed_mask & bit) != 0ULL;
      const bool last_key_press = (key_press_mask & bit) != 0ULL;
      const uint8_t current_layer = layout_get_current_layer();

      bool kb_disabled = false;
      if (current_layer == 0) {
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
            active_ak_mask |= bit;
            ak_event = (advanced_key_event_t){
                .type = AK_EVENT_TYPE_PRESS,
                .key = (uint8_t)i,
                .keycode = keycode,
                .ak_index = (uint8_t)(ak_index - 1),
            };
            advanced_key_process(&ak_event);
            has_non_tap_hold_press |=
                (CURRENT_PROFILE.advanced_keys[ak_index - 1].type !=
                 AK_TYPE_TAP_HOLD);
          } else {
            active_keycodes[i] = keycode;
            layout_register((uint8_t)i, keycode);
            has_non_tap_hold_press |= (keycode != KC_NO);
          }
          key_press_mask |= bit;
        }
      } else if (!pressed && last_key_press) {
        const uint8_t keycode = active_keycodes[i];
        const uint8_t ak_index = active_advanced_keys[i];

        if (ak_index) {
          active_advanced_keys[i] = 0;
          active_ak_mask &= ~bit;
          ak_event = (advanced_key_event_t){
              .type = AK_EVENT_TYPE_RELEASE,
              .key = (uint8_t)i,
              .keycode = keycode,
              .ak_index = (uint8_t)(ak_index - 1),
          };
          advanced_key_process(&ak_event);
        } else {
          active_keycodes[i] = KC_NO;
          layout_unregister((uint8_t)i, keycode);
        }
        key_press_mask &= ~bit;
      } else if (pressed && last_key_press) {
        const uint8_t ak_index = active_advanced_keys[i];
        if (ak_index) {
          ak_event = (advanced_key_event_t){
              .type = AK_EVENT_TYPE_HOLD,
              .key = (uint8_t)i,
              .keycode = active_keycodes[i],
              .ak_index = (uint8_t)(ak_index - 1),
          };
          advanced_key_process(&ak_event);
        }
      }
    }
  } else {
    // Tier 0 fast path: visit ONLY keys with press/release edges or held AKs.
    uint64_t visit =
        (cur_pressed_mask ^ key_press_mask) | (cur_pressed_mask & active_ak_mask);
    while (visit != 0ULL) {
      const uint32_t i = (uint32_t)__builtin_ctzll(visit);
      const uint64_t bit = (1ULL << i);
      visit &= visit - 1ULL;

      const bool pressed = (cur_pressed_mask & bit) != 0ULL;
      const bool last_key_press = (key_press_mask & bit) != 0ULL;
      const uint8_t current_layer = layout_get_current_layer();

      if (pressed && !last_key_press) {
        if ((current_layer == 0) && bitmap_get(key_disabled, i))
          continue;

        const uint8_t keycode = layout_get_keycode(current_layer, (uint8_t)i);
        const uint8_t ak_index = advanced_key_indices[current_layer][i];

        if (ak_index) {
          active_advanced_keys[i] = ak_index;
          active_ak_mask |= bit;
          ak_event = (advanced_key_event_t){
              .type = AK_EVENT_TYPE_PRESS,
              .key = (uint8_t)i,
              .keycode = keycode,
              .ak_index = (uint8_t)(ak_index - 1),
          };
          advanced_key_process(&ak_event);
          has_non_tap_hold_press |=
              (CURRENT_PROFILE.advanced_keys[ak_index - 1].type !=
               AK_TYPE_TAP_HOLD);
        } else {
          active_keycodes[i] = keycode;
          layout_register((uint8_t)i, keycode);
          has_non_tap_hold_press |= (keycode != KC_NO);
        }
        key_press_mask |= bit;
      } else if (!pressed && last_key_press) {
        const uint8_t keycode = active_keycodes[i];
        const uint8_t ak_index = active_advanced_keys[i];

        if (ak_index) {
          active_advanced_keys[i] = 0;
          active_ak_mask &= ~bit;
          ak_event = (advanced_key_event_t){
              .type = AK_EVENT_TYPE_RELEASE,
              .key = (uint8_t)i,
              .keycode = keycode,
              .ak_index = (uint8_t)(ak_index - 1),
          };
          advanced_key_process(&ak_event);
        } else {
          active_keycodes[i] = KC_NO;
          layout_unregister((uint8_t)i, keycode);
        }
        key_press_mask &= ~bit;
      } else if (pressed && last_key_press) {
        const uint8_t ak_index = active_advanced_keys[i];
        if (ak_index) {
          ak_event = (advanced_key_event_t){
              .type = AK_EVENT_TYPE_HOLD,
              .key = (uint8_t)i,
              .keycode = active_keycodes[i],
              .ak_index = (uint8_t)(ak_index - 1),
          };
          advanced_key_process(&ak_event);
        }
      }
    }
  }

  if (has_non_tap_hold_press || timer_elapsed(last_ak_tick) > 0) {
    // We only need to tick the advanced keys every 1ms, or when there is a
    // non-Tap-Hold key press event since these are the only cases that
    // the advanced keys might perform an action.
    advanced_key_tick(has_non_tap_hold_press);
    last_ak_tick = timer_read();
  }

  if (should_send_reports) {
    hid_send_reports();
    should_send_reports = false;
  }

  // Process deferred actions for the next matrix scan
  deferred_action_process();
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
  active_ak_mask = 0ULL;

  bool status = EECONFIG_WRITE(current_profile, &profile);
  if (status && profile != 0)
    status = EECONFIG_WRITE(last_non_default_profile, &profile);
  layout_load_advanced_keys();
#if defined(MAD60HE_V2_RGB_ENABLED) && MAD60HE_V2_RGB_ENABLED
  rgb_notify_layer_change();
#endif

  return status;
}

void layout_register(uint8_t key, uint8_t keycode) {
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
    perf_config_flush_pending_saves();
    board_enter_bootloader();
    break;

  default:
    break;
  }
}

void layout_unregister(uint8_t key, uint8_t keycode) {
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
