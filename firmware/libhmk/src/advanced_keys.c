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

#include "advanced_keys.h"

#include "deferred_actions.h"
#include "eeconfig.h"
#include "hardware/hardware.h"
#include "keycodes.h"
#include "layout.h"
#include "matrix.h"

static advanced_key_state_t ak_states[NUM_ADVANCED_KEYS];
static bool has_tickable_ak = false;

static void advanced_key_null_bind_reset_state(ak_state_null_bind_t *state) {
  state->is_pressed[0] = state->is_pressed[1] = false;
  state->keycodes[0] = state->keycodes[1] = KC_NO;
  state->last_pressed = 0;
}

HMK_RAMFUNC static void advanced_key_null_bind(const advanced_key_event_t *event) {
  const null_bind_t *null_bind =
      &CURRENT_PROFILE.advanced_keys[event->ak_index].null_bind;
  ak_state_null_bind_t *state = &ak_states[event->ak_index].null_bind;

  const uint8_t keys[] = {
      CURRENT_PROFILE.advanced_keys[event->ak_index].key,
      null_bind->secondary_key,
  };
  if (keys[0] >= NUM_KEYS || keys[1] >= NUM_KEYS)
    return;

  const uint8_t index = event->key == keys[0] ? 0 : 1;

  // Update the active keycodes
  switch (event->type) {
  case AK_EVENT_TYPE_PRESS:
    state->keycodes[index] = event->keycode;
    state->last_pressed = index;
    break;

  case AK_EVENT_TYPE_RELEASE:
    if (state->is_pressed[index]) {
      // Also release the key if it is registered
      layout_unregister(keys[index], state->keycodes[index]);
      state->is_pressed[index] = false;
    }
    state->keycodes[index] = KC_NO;
    break;

  default:
    break;
  }

  bool is_pressed[] = {
      state->keycodes[0] != KC_NO,
      state->keycodes[1] != KC_NO,
  };
  if (is_pressed[0] && is_pressed[1]) {
    // Both keys are pressed so we perform the Null Bind resolution.
    if ((null_bind->bottom_out_point > 0) &&
        (key_matrix[keys[0]].distance >= null_bind->bottom_out_point) &&
        (key_matrix[keys[1]].distance >= null_bind->bottom_out_point)) {
      // Input on both bottom out is enabled and both keys are bottomed out so
      // we register both keys.
      is_pressed[0] = is_pressed[1] = true;
    } else if (null_bind->behavior == NB_BEHAVIOR_DISTANCE) {
      // Compare physical travel distances in microns with 20 um hysteresis
      // when both keys are held so sensor jitter never chatters the winner.
      const uint16_t d[2] = {
          key_matrix[keys[0]].distance_um,
          key_matrix[keys[1]].distance_um,
      };
      if (state->is_pressed[0] != state->is_pressed[1]) {
        const uint8_t current = state->is_pressed[0] ? 0U : 1U;
        const uint8_t challenger = (uint8_t)(current ^ 1U);
        if ((uint32_t)d[challenger] >= (uint32_t)d[current] + 20U) {
          is_pressed[challenger] = true;
          is_pressed[current] = false;
        } else {
          is_pressed[current] = true;
          is_pressed[challenger] = false;
        }
      } else if (d[0] != d[1]) {
        is_pressed[0] = (d[0] > d[1]);
        is_pressed[1] = (d[1] > d[0]);
      } else {
        const uint8_t last = state->last_pressed & 1U;
        is_pressed[last] = true;
        is_pressed[last ^ 1U] = false;
      }
    } else {
      // Restore configured exclusivity on press AND when lifting above
      // `bottom_out_point` while holding both keys.
      switch (null_bind->behavior) {
      case NB_BEHAVIOR_PRIMARY:
        is_pressed[0] = true;
        is_pressed[1] = false;
        break;

      case NB_BEHAVIOR_SECONDARY:
        is_pressed[0] = false;
        is_pressed[1] = true;
        break;

      case NB_BEHAVIOR_NEUTRAL:
        is_pressed[0] = false;
        is_pressed[1] = false;
        break;

      case NB_BEHAVIOR_LAST:
      default: {
        const uint8_t last = state->last_pressed & 1U;
        is_pressed[last] = true;
        is_pressed[last ^ 1U] = false;
        break;
      }
      }
    }
  }

  // Two-pass state update: Pass 1 unregisters losing key(s) BEFORE Pass 2
  // registers winning key(s) (prevents transient 7th-key 6KRO eviction!).
  for (uint32_t i = 0; i < 2; i++) {
    if (!is_pressed[i] && state->is_pressed[i]) {
      layout_unregister(keys[i], state->keycodes[i]);
      state->is_pressed[i] = false;
    }
  }
  for (uint32_t i = 0; i < 2; i++) {
    if (is_pressed[i] && !state->is_pressed[i]) {
      layout_register(keys[i], state->keycodes[i]);
      state->is_pressed[i] = true;
    }
  }
}

static void advanced_key_dynamic_keystroke_reset_state(
    ak_state_dynamic_keystroke_t *state) {
  for (uint32_t i = 0; i < NUM_DYNAMIC_KEYSTROKE_MAX_BINDINGS; i++)
    state->is_pressed[i] = false;
  state->is_bottomed_out = false;
}

HMK_RAMFUNC static void advanced_key_dynamic_keystroke_stage(
    const dynamic_keystroke_t *dks, ak_state_dynamic_keystroke_t *state,
    uint8_t key, uint8_t event_type) {
  for (uint32_t i = 0; i < NUM_DYNAMIC_KEYSTROKE_MAX_BINDINGS; i++) {
    const uint8_t keycode = dks->keycodes[i];
    // We arrange the event types so that we can use the event type as an index
    // to the bitmap.
    const uint8_t action =
        (dks->bitmap[i] >> ((event_type - AK_EVENT_TYPE_PRESS) * 2)) & 3;

    if (keycode == KC_NO || action == DKS_ACTION_HOLD)
      continue;

    bool just_unregistered = false;
    if (state->is_pressed[i]) {
      // All actions except for `DKS_ACTION_HOLD` require the key to be
      // unregistered first if it was registered. If its deferred PRESS has not
      // executed yet, cancel it instead of calling a no-op unregister that
      // would later leave the key stuck down when the deferred PRESS fires.
      if (!deferred_action_cancel(key, keycode, DEFERRED_ACTION_TYPE_PRESS)) {
        layout_unregister(key, keycode);
        just_unregistered = true;
      }
      state->is_pressed[i] = false;
    }

    if (action == DKS_ACTION_PRESS) {
      if (!just_unregistered) {
        // Fix #3: Zero-delay (0 ms) immediate press when non-conflicting!
        layout_register(key, keycode);
        state->is_pressed[i] = true;
      } else {
        const deferred_action_t deferred_action = {
            .type = DEFERRED_ACTION_TYPE_PRESS,
            .key = key,
            .keycode = keycode,
        };
        state->is_pressed[i] = deferred_action_push(&deferred_action);
      }
    } else if (action == DKS_ACTION_TAP) {
      if (!just_unregistered) {
        // Fix #3: Zero-delay (0 ms) immediate tap press + deferred release!
        const deferred_action_t deferred_release = {
            .type = DEFERRED_ACTION_TYPE_RELEASE,
            .key = key,
            .keycode = keycode,
        };
        if (deferred_action_push(&deferred_release)) {
          layout_register(key, keycode);
        }
      } else {
        const deferred_action_t deferred_action = {
            .type = DEFERRED_ACTION_TYPE_TAP,
            .key = key,
            .keycode = keycode,
        };
        (void)deferred_action_push(&deferred_action);
      }
    }
  }
}

HMK_RAMFUNC static void advanced_key_dynamic_keystroke(const advanced_key_event_t *event) {
  const dynamic_keystroke_t *dks =
      &CURRENT_PROFILE.advanced_keys[event->ak_index].dynamic_keystroke;
  ak_state_dynamic_keystroke_t *state =
      &ak_states[event->ak_index].dynamic_keystroke;

  const bool is_bottomed_out =
      (key_matrix[event->key].distance >= dks->bottom_out_point);
  const bool was_bottomed_out = state->is_bottomed_out;

  if (event->type == AK_EVENT_TYPE_RELEASE) {
    // Key release always takes priority and must never be overwritten by
    // BOTTOM_OUT (e.g. when bottom_out_point == 0).
    state->is_bottomed_out = false;
    matrix_disable_rapid_trigger(event->key, false);
    if (was_bottomed_out) {
      // Fix #2: Fast 1-frame snap-release from bottom-out -> rest must run
      // RELEASE_FROM_BOTTOM_OUT before RELEASE so bottom-out bindings never stick!
      advanced_key_dynamic_keystroke_stage(
          dks, state, event->key, AK_EVENT_TYPE_RELEASE_FROM_BOTTOM_OUT);
    }
    advanced_key_dynamic_keystroke_stage(dks, state, event->key,
                                         AK_EVENT_TYPE_RELEASE);
    return;
  }

  state->is_bottomed_out = is_bottomed_out;

  if (event->type == AK_EVENT_TYPE_PRESS) {
    // Disable Rapid Trigger when the key is bound with Dynamic Keystroke
    matrix_disable_rapid_trigger(event->key, true);
    advanced_key_dynamic_keystroke_stage(dks, state, event->key,
                                         AK_EVENT_TYPE_PRESS);
    if (is_bottomed_out && !was_bottomed_out) {
      // Key slammed past bottom-out in 1 scan frame: process PRESS first, then
      // BOTTOM_OUT so the press stage is never skipped.
      advanced_key_dynamic_keystroke_stage(dks, state, event->key,
                                           AK_EVENT_TYPE_BOTTOM_OUT);
    }
    return;
  }

  // AK_EVENT_TYPE_HOLD
  if (is_bottomed_out && !was_bottomed_out) {
    matrix_disable_rapid_trigger(event->key, true);
    advanced_key_dynamic_keystroke_stage(dks, state, event->key,
                                         AK_EVENT_TYPE_BOTTOM_OUT);
  } else if (!is_bottomed_out && was_bottomed_out) {
    matrix_disable_rapid_trigger(event->key, true);
    advanced_key_dynamic_keystroke_stage(
        dks, state, event->key, AK_EVENT_TYPE_RELEASE_FROM_BOTTOM_OUT);
  }
}

static void advanced_key_tap_hold_reset_state(ak_state_tap_hold_t *state) {
  state->since = 0;
  state->stage = TAP_HOLD_STAGE_NONE;
}

HMK_RAMFUNC static void advanced_key_tap_hold(const advanced_key_event_t *event) {
  static deferred_action_t deferred_action = {0};

  const tap_hold_t *tap_hold =
      &CURRENT_PROFILE.advanced_keys[event->ak_index].tap_hold;
  ak_state_tap_hold_t *state = &ak_states[event->ak_index].tap_hold;

  switch (event->type) {
  case AK_EVENT_TYPE_PRESS:
    state->since = timer_read_fast();
    state->stage = TAP_HOLD_STAGE_TAP;
    break;

  case AK_EVENT_TYPE_RELEASE:
    if (state->stage == TAP_HOLD_STAGE_TAP) {
      deferred_action = (deferred_action_t){
          .type = DEFERRED_ACTION_TYPE_RELEASE,
          .key = event->key,
          .keycode = tap_hold->tap_keycode,
      };
      if (deferred_action_push(&deferred_action))
        // We only perform the tap action if the release action was
        // successfully.
        layout_register(event->key, tap_hold->tap_keycode);
    } else if (state->stage == TAP_HOLD_STAGE_HOLD)
      layout_unregister(event->key, tap_hold->hold_keycode);
    state->stage = TAP_HOLD_STAGE_NONE;
    break;

  default:
    break;
  }
}

static void advanced_key_toggle_reset_state(ak_state_toggle_t *state) {
  state->since = 0;
  state->stage = TOGGLE_STAGE_NONE;
  state->is_toggled = false;
}

HMK_RAMFUNC static void advanced_key_toggle(const advanced_key_event_t *event) {
  const toggle_t *toggle =
      &CURRENT_PROFILE.advanced_keys[event->ak_index].toggle;
  ak_state_toggle_t *state = &ak_states[event->ak_index].toggle;

  switch (event->type) {
  case AK_EVENT_TYPE_PRESS:
    if (!state->is_toggled) {
      layout_register(event->key, toggle->keycode);
      state->is_toggled = true;
      state->since = timer_read_fast();
      state->stage = TOGGLE_STAGE_TOGGLE;
    } else {
      // Already toggled ON (key already registered): switch to normal behavior
      // so the upcoming release unregisters it cleanly once.
      state->is_toggled = false;
      state->stage = TOGGLE_STAGE_NORMAL;
    }
    break;

  case AK_EVENT_TYPE_RELEASE:
    if (!state->is_toggled)
      layout_unregister(event->key, toggle->keycode);
    state->stage = TOGGLE_STAGE_NONE;
    break;

  default:
    break;
  }
}

#define MAX_MACRO_STEPS_PER_PRESS 128U

static void advanced_key_macro_reset_state(ak_state_macro_t *state) {
  state->since = 0;
  state->deferred_tap_ticks = 0;
  state->steps_run = 0;
  state->current_node = MACRO_NODE_NONE;
  state->num_active_keycodes = 0;
}

static bool advanced_key_macro_has_active_keycode(const ak_state_macro_t *state,
                                                  uint8_t keycode) {
  for (uint32_t i = 0; i < state->num_active_keycodes; i++) {
    if (state->active_keycodes[i] == keycode)
      return true;
  }
  return false;
}

static void advanced_key_macro_add_active_keycode(ak_state_macro_t *state,
                                                  uint8_t keycode) {
  if (keycode == KC_NO ||
      state->num_active_keycodes >= MAX_MACRO_ACTIVE_KEYCODES)
    return;

  if (advanced_key_macro_has_active_keycode(state, keycode))
    return;

  state->active_keycodes[state->num_active_keycodes] = keycode;
  state->num_active_keycodes++;
}

static void advanced_key_macro_remove_active_keycode(ak_state_macro_t *state,
                                                     uint8_t keycode) {
  for (uint32_t i = 0; i < state->num_active_keycodes; i++) {
    if (state->active_keycodes[i] == keycode) {
      memmove(state->active_keycodes + i, state->active_keycodes + i + 1,
              sizeof(uint8_t) * (state->num_active_keycodes - i - 1));
      state->num_active_keycodes--;
      break;
    }
  }
}

static void advanced_key_macro_stop(ak_state_macro_t *state, uint8_t key) {
  for (uint32_t i = 0; i < state->num_active_keycodes; i++)
    layout_unregister(key, state->active_keycodes[i]);

  advanced_key_macro_reset_state(state);
}

static void advanced_key_macro_run_step(ak_state_macro_t *state, uint8_t key,
                                        macro_node_id_t node_id) {
  if (node_id == MACRO_NODE_NONE || node_id >= NUM_MACRO_NODES ||
      state->steps_run >= MAX_MACRO_STEPS_PER_PRESS) {
    state->current_node = MACRO_NODE_NONE;
    return;
  }

  state->steps_run++;
  const macro_node_t *node = &CURRENT_PROFILE.macros[node_id];
  state->current_node = node_id;
  state->since = timer_read_fast();

  switch (node->action) {
  case MACRO_ACTION_PRESS:
    if (!advanced_key_macro_has_active_keycode(state, node->keycode)) {
      layout_register(key, node->keycode);
      advanced_key_macro_add_active_keycode(state, node->keycode);
    }
    break;

  case MACRO_ACTION_TAP:
    if (!advanced_key_macro_has_active_keycode(state, node->keycode)) {
      layout_register(key, node->keycode);
      advanced_key_macro_add_active_keycode(state, node->keycode);
    }
    state->deferred_tap_ticks =
        (uint16_t)M_MAX(1U, (uint32_t)CURRENT_PROFILE.tick_rate);
    break;

  case MACRO_ACTION_RELEASE:
    if (advanced_key_macro_has_active_keycode(state, node->keycode)) {
      layout_unregister(key, node->keycode);
      advanced_key_macro_remove_active_keycode(state, node->keycode);
    }
    break;

  default:
    break;
  }
}

static void advanced_key_macro(const advanced_key_event_t *event) {
  const macro_t *macro = &CURRENT_PROFILE.advanced_keys[event->ak_index].macro;
  ak_state_macro_t *state = &ak_states[event->ak_index].macro;

  switch (event->type) {
  case AK_EVENT_TYPE_PRESS:
    advanced_key_macro_stop(state, event->key);
    advanced_key_macro_run_step(state, event->key, macro->head);
    break;

  case AK_EVENT_TYPE_RELEASE:
    advanced_key_macro_stop(state, event->key);
    break;

  default:
    break;
  }
}

static void advanced_key_reset_states(void) {
  memset(ak_states, 0, sizeof(ak_states));
  has_tickable_ak = false;

  for (uint32_t i = 0; i < NUM_ADVANCED_KEYS; i++) {
    const advanced_key_t *ak = &CURRENT_PROFILE.advanced_keys[i];
    advanced_key_state_t *state = &ak_states[i];

    switch (ak->type) {
    case AK_TYPE_NULL_BIND:
      advanced_key_null_bind_reset_state(&state->null_bind);
      break;

    case AK_TYPE_DYNAMIC_KEYSTROKE:
      advanced_key_dynamic_keystroke_reset_state(&state->dynamic_keystroke);
      break;

    case AK_TYPE_TAP_HOLD:
      advanced_key_tap_hold_reset_state(&state->tap_hold);
      has_tickable_ak = true;
      break;

    case AK_TYPE_TOGGLE:
      advanced_key_toggle_reset_state(&state->toggle);
      has_tickable_ak = true;
      break;

    case AK_TYPE_MACRO:
      advanced_key_macro_reset_state(&state->macro);
      has_tickable_ak = true;
      break;

    default:
      break;
    }
  }
}

void advanced_key_init(void) { advanced_key_reset_states(); }

void advanced_key_clear(void) {
  // Release any keys that are currently pressed
  for (uint32_t i = 0; i < NUM_ADVANCED_KEYS; i++) {
    const advanced_key_t *ak = &CURRENT_PROFILE.advanced_keys[i];
    advanced_key_state_t *state = &ak_states[i];

    switch (ak->type) {
    case AK_TYPE_NULL_BIND:
      if (state->null_bind.is_pressed[0])
        layout_unregister(ak->key, state->null_bind.keycodes[0]);
      if (state->null_bind.is_pressed[1])
        layout_unregister(ak->null_bind.secondary_key,
                          state->null_bind.keycodes[1]);
      break;

    case AK_TYPE_DYNAMIC_KEYSTROKE:
      for (uint32_t j = 0; j < NUM_DYNAMIC_KEYSTROKE_MAX_BINDINGS; j++) {
        if (state->dynamic_keystroke.is_pressed[j] &&
            !deferred_action_cancel(ak->key, ak->dynamic_keystroke.keycodes[j],
                                    DEFERRED_ACTION_TYPE_PRESS))
          layout_unregister(ak->key, ak->dynamic_keystroke.keycodes[j]);
      }
      // Always restore Rapid Trigger so it never stays permanently disabled
      // across profile switches or advanced key reloads.
      if (ak->key < NUM_KEYS)
        matrix_disable_rapid_trigger(ak->key, false);
      break;

    case AK_TYPE_TAP_HOLD:
      if (state->tap_hold.stage == TAP_HOLD_STAGE_HOLD)
        layout_unregister(ak->key, ak->tap_hold.hold_keycode);
      break;

    case AK_TYPE_TOGGLE:
      if (state->toggle.stage != TOGGLE_STAGE_NONE || state->toggle.is_toggled)
        layout_unregister(ak->key, ak->toggle.keycode);
      break;

    case AK_TYPE_MACRO:
      advanced_key_macro_stop(&state->macro, ak->key);
      break;

    default:
      break;
    }
  }

  // Flush any already-registered deferred tap releases and drop pending
  // deferred presses/taps so nothing fires after the clear.
  deferred_action_clear();

  // Clear the advanced key states
  advanced_key_reset_states();
}

HMK_RAMFUNC void advanced_key_process(const advanced_key_event_t *event) {
  if (event->ak_index >= NUM_ADVANCED_KEYS)
    return;

  switch (CURRENT_PROFILE.advanced_keys[event->ak_index].type) {
  case AK_TYPE_NULL_BIND:
    advanced_key_null_bind(event);
    break;

  case AK_TYPE_DYNAMIC_KEYSTROKE:
    advanced_key_dynamic_keystroke(event);
    break;

  case AK_TYPE_TAP_HOLD:
    advanced_key_tap_hold(event);
    break;

  case AK_TYPE_TOGGLE:
    advanced_key_toggle(event);
    break;

  case AK_TYPE_MACRO:
    advanced_key_macro(event);
    break;

  default:
    break;
  }
}

HMK_RAMFUNC void advanced_key_tick(bool has_non_tap_hold_press) {
  if (!has_tickable_ak)
    return;

  for (uint32_t i = 0; i < NUM_ADVANCED_KEYS; i++) {
    const advanced_key_t *ak = &CURRENT_PROFILE.advanced_keys[i];
    advanced_key_state_t *state = &ak_states[i];

    switch (ak->type) {
    case AK_TYPE_TAP_HOLD:
      if (state->tap_hold.stage == TAP_HOLD_STAGE_TAP &&
          // If hold on other key press is enabled, immediately register the
          // hold key when another non-Tap-Hold key is pressed.
          ((has_non_tap_hold_press &&
            (ak->tap_hold.hold_on_other_key_press != 0)) ||
           // Otherwise, the key must be held for the tapping term.
           timer_elapsed(state->tap_hold.since) >= ak->tap_hold.tapping_term)) {
        layout_register(ak->key, ak->tap_hold.hold_keycode);
        state->tap_hold.stage = TAP_HOLD_STAGE_HOLD;
      }
      break;

    case AK_TYPE_TOGGLE:
      if (state->toggle.stage == TOGGLE_STAGE_TOGGLE &&
          timer_elapsed(state->toggle.since) >= ak->toggle.tapping_term) {
        // If the key is held for more than the tapping term, switch to the
        // normal key behavior.
        state->toggle.stage = TOGGLE_STAGE_NORMAL;
        // Always toggle the key off when in normal behavior
        state->toggle.is_toggled = false;
      }
      break;

    case AK_TYPE_MACRO:
      if (state->macro.current_node != MACRO_NODE_NONE &&
          state->macro.current_node < NUM_MACRO_NODES) {
        const macro_node_t *current_node =
            &CURRENT_PROFILE.macros[state->macro.current_node];

        const uint32_t elapsed_ms = timer_elapsed(state->macro.since);
        const bool delay_elapsed = elapsed_ms >= current_node->delay;
        switch (current_node->action) {
        case MACRO_ACTION_TAP:
          // Hold MACRO_ACTION_TAP for at least `deferred_tap_ticks` FULL ms
          // using real elapsed time (not per-keypress decrements), and run
          // the next step on a subsequent scan after release.
          if (state->macro.deferred_tap_ticks > 0U) {
            if (elapsed_ms > (uint32_t)state->macro.deferred_tap_ticks) {
              layout_unregister(ak->key, current_node->keycode);
              advanced_key_macro_remove_active_keycode(&state->macro,
                                                       current_node->keycode);
              state->macro.deferred_tap_ticks = 0U;
            }
          } else if (delay_elapsed) {
            // Unlike other actions, we wait for both the delay and the
            // tap hold duration to elapse before running the next step.
            advanced_key_macro_run_step(&state->macro, ak->key,
                                        current_node->next);
          }
          break;

        case MACRO_ACTION_PRESS:
        case MACRO_ACTION_RELEASE:
          if (delay_elapsed)
            advanced_key_macro_run_step(&state->macro, ak->key,
                                        current_node->next);
          break;

        default:
          break;
        }
      }
      break;

    default:
      break;
    }
  }
}
