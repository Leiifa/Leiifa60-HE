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

#include "matrix.h"

#include "distance.h"
#include "eeconfig.h"
#include "hardware/hardware.h"
#include "lib/bitmap.h"
#if defined(MAD60HE_V2_RGB_ENABLED) && MAD60HE_V2_RGB_ENABLED
#include "rgb_engine.h"
#endif
#include "switch_types.h"
#include "tusb.h"

__attribute__((always_inline)) static inline uint16_t
matrix_convert_adc(uint16_t raw) {
#if defined(MATRIX_INVERT_ADC_VALUES)
  return (uint16_t)(ADC_MAX_VALUE - raw);
#else
  return raw;
#endif
}

__attribute__((always_inline)) static inline uint16_t
matrix_safe_initial_rest(void) {
  const uint16_t v = eeconfig->calibration.initial_rest_value;
  return (v >= 400U && v <= 3000U) ? v : 1400U;
}

__attribute__((always_inline)) static inline uint16_t
matrix_safe_initial_bottom_out(void) {
  const uint16_t v = eeconfig->calibration.initial_bottom_out_threshold;
  return (v >= 300U && v <= 3000U) ? v : 950U;
}

__attribute__((always_inline)) static inline uint16_t
matrix_bottom_out_value(uint8_t key, uint16_t rest_value) {
  const uint16_t saved = eeconfig->bottom_out_threshold[key];
  const uint16_t span =
      (saved >= 300U) ? saved : matrix_safe_initial_bottom_out();
  return (uint16_t)M_MIN((uint32_t)rest_value + (uint32_t)span,
                         (uint32_t)ADC_MAX_VALUE);
}

key_state_t key_matrix[NUM_KEYS];

// Q4 fixed-point (4 fractional bits) adaptive EMA accumulator per key
static uint32_t adc_ema_q4[NUM_KEYS];
// Calibrated rest baseline per key (caps upward idle rest-drift)
static uint16_t adc_cal_rest_value[NUM_KEYS];
// Last processed full-board ADC frame sequence number (1:1 pacing)
static uint32_t last_scan_frame = 0U;
// Timestamp (ms) of last gentle idle rest-drift update
static uint32_t last_drift_ms = 0U;
// True whenever any key currently has active travel (distance >= 10)
static bool active_travel_any = false;

// Bitmap for tracking which keys have Rapid Trigger disabled
static bitmap_t rapid_trigger_disabled[] = MAKE_BITMAP(NUM_KEYS);

void matrix_init(void) { matrix_recalibrate(false); }

void matrix_reset_bottom_out_ram(void) {
  const uint16_t init_bot = matrix_safe_initial_bottom_out();
  for (uint32_t i = 0U; i < NUM_KEYS; i++) {
    key_matrix[i].adc_bottom_out_value = (uint16_t)M_MIN(
        (uint32_t)key_matrix[i].adc_rest_value + (uint32_t)init_bot,
        (uint32_t)ADC_MAX_VALUE);
  }
}

void matrix_refresh_bottom_out_ram(void) {
  for (uint32_t i = 0U; i < NUM_KEYS; i++) {
    const uint16_t min_bot =
        matrix_bottom_out_value((uint8_t)i, key_matrix[i].adc_rest_value);
    key_matrix[i].adc_bottom_out_value =
        (uint16_t)M_MAX(key_matrix[i].adc_bottom_out_value, min_bot);
  }
}

bool matrix_has_active_travel(void) { return active_travel_any; }

bool matrix_has_new_frame(void) {
  return analog_frame_count() != last_scan_frame;
}

void matrix_recalibrate(bool reset_bottom_out_threshold) {
  if (reset_bottom_out_threshold) {
    uint16_t bottom_out_threshold[NUM_KEYS] = {0};
    EECONFIG_WRITE(bottom_out_threshold, bottom_out_threshold);
  }

  const uint16_t init_rest = matrix_safe_initial_rest();
  uint32_t sum[NUM_KEYS] = {0};
  for (uint32_t i = 0U; i < NUM_KEYS; i++) {
    key_matrix[i].adc_filtered = init_rest;
    key_matrix[i].adc_rest_value = init_rest;
    adc_cal_rest_value[i] = init_rest;
    key_matrix[i].adc_bottom_out_value =
        matrix_bottom_out_value((uint8_t)i, init_rest);
    key_matrix[i].distance = 0U;
    key_matrix[i].extremum = 0U;
    key_matrix[i].key_dir = KEY_DIR_INACTIVE;
    key_matrix[i].is_pressed = false;
    adc_ema_q4[i] = (uint32_t)init_rest << 4;
  }

  // Average fresh full-board ADC frames across the calibration window instead
  // of latching to the single lowest noise dip (fixes W/Shift/M rest offset).
  const uint32_t calibration_start = timer_read();
  const uint32_t warmup_ms = 50U;
  uint32_t prev_frame = analog_frame_count();
  uint32_t frames = 0U;

  while (timer_elapsed(calibration_start) < MATRIX_CALIBRATION_DURATION) {
#if defined(MAD60HE_V2_SAFE_BOOT)
    board_watchdog_feed();
#endif
#if defined(MAD60HE_V2_RGB_ENABLED) && MAD60HE_V2_RGB_ENABLED
    rgb_hw_poll_dma();
#endif
    if (tud_inited())
      tud_task();
    analog_task();

    const uint32_t cur_frame = analog_frame_count();
    if (cur_frame == prev_frame)
      continue;
    prev_frame = cur_frame;

    if (timer_elapsed(calibration_start) < warmup_ms)
      continue;

    const volatile uint16_t *const adc_bank = analog_read_bank_ptr();
    for (uint32_t i = 0U; i < NUM_KEYS; i++) {
      sum[i] += matrix_convert_adc(adc_bank[i]);
    }
    frames++;
  }

  const uint32_t min_cal_rest =
      (init_rest > 500U) ? ((uint32_t)init_rest - 500U) : 400U;
  const uint32_t max_cal_rest =
      M_MIN((uint32_t)init_rest + 400U, (uint32_t)ADC_MAX_VALUE);
  for (uint32_t i = 0U; i < NUM_KEYS; i++) {
    uint16_t rest = init_rest;
    if (frames > 0U) {
      const uint32_t mean = (sum[i] + (frames >> 1)) / frames;
      if (mean >= min_cal_rest && mean < max_cal_rest) {
        rest = (uint16_t)mean;
      }
    }
    key_matrix[i].adc_rest_value = rest;
    adc_cal_rest_value[i] = rest;
    key_matrix[i].adc_filtered = rest;
    adc_ema_q4[i] = (uint32_t)rest << 4;
    key_matrix[i].adc_bottom_out_value =
        matrix_bottom_out_value((uint8_t)i, rest);
  }

  active_travel_any = false;
  last_scan_frame = analog_frame_count();
  last_drift_ms = timer_read();
}

__attribute__((optimize("O2"))) bool matrix_scan(void) {
  // Pace 1:1 to completed full-board ADC sweeps (~3.0 kHz tear-free scan) so
  // the adaptive EMA filter actually operates at the ADC rate instead of
  // collapsing in the main while(1) loop!
  const uint32_t cur_frame = analog_frame_count();
  if (cur_frame == last_scan_frame)
    return false;
  last_scan_frame = cur_frame;

  const uint32_t now_ms = timer_read();
  const bool do_drift = (now_ms - last_drift_ms) >= MATRIX_DRIFT_INTERVAL_MS;
  if (do_drift)
    last_drift_ms = now_ms;

  const volatile uint16_t *const adc_bank = analog_read_bank_ptr();
#if defined(MATRIX_RAPTOR_KEY_MASK)
  const uint64_t raptor_mask = switch_types_raptor_mask();
#endif
  bool any_travel = false;

  for (uint32_t i = 0U; i < NUM_KEYS; i++) {
    const uint16_t raw = matrix_convert_adc(adc_bank[i]);
    const int32_t target_q4 = (int32_t)raw << 4;
    int32_t cur_q4 = (int32_t)adc_ema_q4[i];
    const int32_t err_q4 = target_q4 - cur_q4;
    const uint32_t abs_err_q4 = (uint32_t)(err_q4 < 0 ? -err_q4 : err_q4);

    // Rounded symmetric adaptive EMA:
    // - Fast keypresses (|d| >= MATRIX_FAST_DELTA_COUNTS, 6 cnt): alpha = 1/2
    // - Medium motion   (|d| >= MATRIX_MED_DELTA_COUNTS,  3 cnt): alpha = 1/4
    // - Quiet / rest    (|d| <  MATRIX_MED_DELTA_COUNTS,  3 cnt): alpha = 1/8
    int32_t step_q4;
    if (abs_err_q4 >= (MATRIX_FAST_DELTA_COUNTS << 4)) {
      step_q4 = (err_q4 >= 0) ? ((err_q4 + 1) >> 1) : -((-err_q4 + 1) >> 1);
    } else if (abs_err_q4 >= (MATRIX_MED_DELTA_COUNTS << 4)) {
      step_q4 = (err_q4 >= 0) ? ((err_q4 + 2) >> 2) : -((-err_q4 + 2) >> 2);
    } else {
      step_q4 = (err_q4 >= 0) ? ((err_q4 + 4) >> 3) : -((-err_q4 + 4) >> 3);
    }
    cur_q4 += step_q4;
    if (cur_q4 < 0)
      cur_q4 = 0;
    adc_ema_q4[i] = (uint32_t)cur_q4;

    const uint16_t new_adc_filtered = (uint16_t)((adc_ema_q4[i] + 8U) >> 4);

    key_matrix[i].adc_filtered = new_adc_filtered;

    // Gentle idle rest-baseline drift tracking (handles RGB load / thermal
    // shifts without ever absorbing an intentional finger press or hovering
    // finger in active Rapid Trigger state)
    if (do_drift && !key_matrix[i].is_pressed &&
        key_matrix[i].key_dir == KEY_DIR_INACTIVE) {
      const uint16_t old_rest = key_matrix[i].adc_rest_value;
      const uint16_t old_span =
          (key_matrix[i].adc_bottom_out_value > old_rest)
              ? (uint16_t)(key_matrix[i].adc_bottom_out_value - old_rest)
              : 0U;
      uint16_t new_rest = old_rest;

      const uint16_t max_rest = (uint16_t)M_MIN(
          (uint32_t)adc_cal_rest_value[i] + (uint32_t)MATRIX_DRIFT_UP_LIMIT,
          (uint32_t)ADC_MAX_VALUE);
      const uint16_t min_rest =
          (adc_cal_rest_value[i] > (uint16_t)MATRIX_DRIFT_DOWN_LIMIT)
              ? (uint16_t)(adc_cal_rest_value[i] -
                           (uint16_t)MATRIX_DRIFT_DOWN_LIMIT)
              : 0U;

      if (new_adc_filtered < old_rest) {
        const uint16_t drop = (uint16_t)(old_rest - new_adc_filtered);
        if (drop > 20U && abs_err_q4 < (8U << 4)) {
          // Large sustained drop (e.g., hot-swapped switch with higher rest
          // magnet distance): track down smoothly and update cal anchor.
          new_rest = (uint16_t)(old_rest - M_MIN(drop, (uint16_t)4U));
          if (new_rest < adc_cal_rest_value[i]) {
            adc_cal_rest_value[i] = new_rest;
          }
        } else if (drop >= 2U && old_rest > min_rest &&
                   abs_err_q4 < (4U << 4)) {
          // Gentle downward drift only when settled >= 2 cnt below rest, so
          // 1-count noise dips never ratchet the rest baseline downward.
          new_rest = (uint16_t)(old_rest - 1U);
        }
      } else if (new_adc_filtered > old_rest && old_rest < max_rest) {
        const uint16_t rise = (uint16_t)(new_adc_filtered - old_rest);
        if (rise >= 2U && rise <= (uint16_t)MATRIX_DRIFT_UP_LIMIT &&
            abs_err_q4 < (4U << 4)) {
          new_rest = (uint16_t)(old_rest + 1U);
        }
      }

      if (new_rest != old_rest) {
        key_matrix[i].adc_rest_value = new_rest;
        const uint16_t min_bot = matrix_bottom_out_value((uint8_t)i, new_rest);
        const uint16_t span_bot =
            (uint16_t)M_MIN((uint32_t)new_rest + (uint32_t)old_span,
                            (uint32_t)ADC_MAX_VALUE);
        key_matrix[i].adc_bottom_out_value = M_MAX(min_bot, span_bot);
      }
    }

    // Expand bottom-out gently ONLY when settled at bottom-out (abs_err < 16).
    // - Uncalibrated keys (saved_span == 0) and keys already mid-swap converge
    //   at +MATRIX_CALIBRATION_EPSILON (5 cnt) to capture the true peak.
    // - Already-calibrated keys require exceeding adc_bottom_out_value by
    //   MATRIX_CALIBRATION_SWAP_MARGIN (120 cnt, ~0.09 mm near magnet) before
    //   expanding, so firm gaming presses and stem/plate flex never ratchet
    //   live_span or creep travel scaling mid-game.
    const uint16_t saved_span = eeconfig->bottom_out_threshold[i];
    const uint16_t cur_bot = key_matrix[i].adc_bottom_out_value;
    const uint16_t cur_rest = key_matrix[i].adc_rest_value;
    const uint16_t cur_live_span =
        (cur_bot > cur_rest) ? (uint16_t)(cur_bot - cur_rest) : 0U;
    const bool already_expanding =
        (saved_span == 0U) || (cur_live_span > saved_span);
    const uint16_t expand_margin =
        already_expanding ? (uint16_t)MATRIX_CALIBRATION_EPSILON
                          : (uint16_t)MATRIX_CALIBRATION_SWAP_MARGIN;
    if ((uint32_t)new_adc_filtered >=
            (uint32_t)cur_bot + (uint32_t)expand_margin &&
        abs_err_q4 < (16U << 4)) {
      const uint16_t diff = (uint16_t)(new_adc_filtered - cur_bot);
      const uint16_t step = (uint16_t)M_MAX((uint32_t)1U, (uint32_t)(diff >> 2));
      key_matrix[i].adc_bottom_out_value =
          (uint16_t)M_MIN((uint32_t)cur_bot + step, (uint32_t)ADC_MAX_VALUE);
    }

    // Stock-style noise-gated distance lookup:
    // - Quiet rest gate: adc <= rest + MATRIX_REST_DEADBAND -> distance = 0
    // - Bottom-out lock: adc >= effective_bottom -> distance = 255
    // - Active stroke: normalize from true `rest` (without subtracting the
    //   rest deadband from the origin) so light 0.10-0.20 mm actuations stay
    //   true to physical travel instead of shifting deeper by the noise gate.
    const uint16_t rest = key_matrix[i].adc_rest_value;
    const uint32_t rest_gate =
        (uint32_t)rest + (uint32_t)MATRIX_REST_DEADBAND;

    // Fast path for keys already settled at rest: skips bottom-out math,
    // distance LUT division, and actuation/RT state machine (~40% faster scan).
    if ((uint32_t)new_adc_filtered <= rest_gate &&
        key_matrix[i].distance == 0U &&
        !key_matrix[i].is_pressed &&
        key_matrix[i].key_dir == KEY_DIR_INACTIVE) {
      continue;
    }

    const uint16_t raw_bottom = key_matrix[i].adc_bottom_out_value;
    const uint16_t effective_bottom =
        ((uint32_t)raw_bottom >
         rest_gate + (uint32_t)MATRIX_BOTTOM_DEADBAND + 64U)
            ? (uint16_t)((uint32_t)raw_bottom -
                         (uint32_t)MATRIX_BOTTOM_DEADBAND)
            : raw_bottom;

    if ((uint32_t)new_adc_filtered <= rest_gate ||
        (uint32_t)effective_bottom <= rest_gate) {
      key_matrix[i].distance = 0U;
    } else if (new_adc_filtered >= effective_bottom) {
      key_matrix[i].distance = 255U;
    } else {
      const uint32_t span = (uint32_t)effective_bottom - (uint32_t)rest;
      uint32_t idx = ((uint32_t)new_adc_filtered - (uint32_t)rest) *
                     ((uint32_t)DISTANCE_LUT_SIZE - 1U) / span;
      if (idx >= (uint32_t)DISTANCE_LUT_SIZE) {
        idx = (uint32_t)DISTANCE_LUT_SIZE - 1U;
      }
#if defined(MATRIX_RAPTOR_KEY_MASK)
      const uint8_t *const lut =
          (i < 64U && (((raptor_mask >> i) & 1ULL) != 0ULL))
              ? distance_lut_raptor
              : distance_lut;
      key_matrix[i].distance = lut[idx];
#else
      key_matrix[i].distance = distance_lut[idx];
#endif
    }

    if (key_matrix[i].distance >= 4U || key_matrix[i].is_pressed ||
        key_matrix[i].key_dir != KEY_DIR_INACTIVE) {
      any_travel = true;
    }

    const actuation_t *actuation = &CURRENT_PROFILE.actuation_map[i];
    const uint8_t act =
        (actuation->actuation_point > 0U) ? actuation->actuation_point : 1U;

    if (bitmap_get(rapid_trigger_disabled, i) || (actuation->rt_down == 0U)) {
      const uint8_t hyst =
          (act > 6U) ? 6U : (uint8_t)M_MAX(1U, (uint32_t)(act >> 1));
      const uint8_t release_pt = (uint8_t)(act - hyst);
      key_matrix[i].key_dir = KEY_DIR_INACTIVE;
      if (key_matrix[i].is_pressed) {
        if (key_matrix[i].distance <= release_pt)
          key_matrix[i].is_pressed = false;
      } else {
        if (key_matrix[i].distance >= act)
          key_matrix[i].is_pressed = true;
      }
    } else {
      const uint8_t reset_point =
          actuation->continuous ? 0U : (uint8_t)(act - 1U);
      const uint8_t rt_down = actuation->rt_down;
      const uint8_t rt_up =
          (actuation->rt_up > 0U) ? actuation->rt_up : rt_down;

      switch (key_matrix[i].key_dir) {
      case KEY_DIR_INACTIVE:
        if (key_matrix[i].distance >= act) {
          // Pressed down past actuation point
          key_matrix[i].extremum = key_matrix[i].distance;
          key_matrix[i].key_dir = KEY_DIR_DOWN;
          key_matrix[i].is_pressed = true;
        }
        break;

      case KEY_DIR_DOWN:
        if (key_matrix[i].distance <= reset_point) {
          // Released past reset point
          key_matrix[i].extremum = key_matrix[i].distance;
          key_matrix[i].key_dir = KEY_DIR_INACTIVE;
          key_matrix[i].is_pressed = false;
        } else if ((uint32_t)key_matrix[i].distance + (uint32_t)rt_up <=
                   (uint32_t)key_matrix[i].extremum) {
          // Released by Rapid Trigger
          key_matrix[i].extremum = key_matrix[i].distance;
          key_matrix[i].key_dir = KEY_DIR_UP;
          key_matrix[i].is_pressed = false;
        } else if (key_matrix[i].distance > key_matrix[i].extremum) {
          // Pressed down further
          key_matrix[i].extremum = key_matrix[i].distance;
        }
        break;

      case KEY_DIR_UP:
        if (key_matrix[i].distance <= reset_point) {
          // Released past reset point
          key_matrix[i].extremum = key_matrix[i].distance;
          key_matrix[i].key_dir = KEY_DIR_INACTIVE;
          key_matrix[i].is_pressed = false;
        } else if ((uint32_t)key_matrix[i].extremum + (uint32_t)rt_down <=
                   (uint32_t)key_matrix[i].distance) {
          // Pressed by Rapid Trigger
          key_matrix[i].extremum = key_matrix[i].distance;
          key_matrix[i].key_dir = KEY_DIR_DOWN;
          key_matrix[i].is_pressed = true;
        } else if (key_matrix[i].distance < key_matrix[i].extremum) {
          // Released further
          key_matrix[i].extremum = key_matrix[i].distance;
        }
        break;

      default:
        break;
      }
    }
  }

  active_travel_any = any_travel;
  return true;
}

bool matrix_reset_keys_bottom_out(const uint8_t *keys, uint8_t count) {
  if (count == 0U || count > NUM_KEYS)
    return false;

  uint16_t bottom_out_threshold[NUM_KEYS];
  memcpy(bottom_out_threshold, eeconfig->bottom_out_threshold,
         sizeof(bottom_out_threshold));

  for (uint32_t j = 0U; j < count; j++) {
    const uint8_t k = keys[j];
    if (k >= NUM_KEYS)
      return false;
    bottom_out_threshold[k] = 0U;
  }

  if (!EECONFIG_WRITE(bottom_out_threshold, bottom_out_threshold))
    return false;

  // Re-baseline rest ADC only for the selected keys (~160 ms fresh-frame
  // average) so hot-swapping a switch with a different resting magnet height
  // recalibrates cleanly without touching any other key.
  uint32_t sum[NUM_KEYS] = {0};
  const uint32_t start = timer_read();
  const uint32_t warmup_ms = 40U;
  const uint32_t duration_ms = 160U;
  uint32_t prev_frame = analog_frame_count();
  uint32_t frames = 0U;

  while (timer_elapsed(start) < duration_ms) {
#if defined(MAD60HE_V2_SAFE_BOOT)
    board_watchdog_feed();
#endif
#if defined(MAD60HE_V2_RGB_ENABLED) && MAD60HE_V2_RGB_ENABLED
    rgb_hw_poll_dma();
#endif
    if (tud_inited())
      tud_task();
    analog_task();

    const uint32_t cur_frame = analog_frame_count();
    if (cur_frame == prev_frame)
      continue;
    prev_frame = cur_frame;

    if (timer_elapsed(start) < warmup_ms)
      continue;

    const volatile uint16_t *const adc_bank = analog_read_bank_ptr();
    for (uint32_t j = 0U; j < count; j++) {
      sum[j] += matrix_convert_adc(adc_bank[keys[j]]);
    }
    frames++;
  }

  const uint16_t init_rest = matrix_safe_initial_rest();
  const uint32_t min_cal_rest =
      (init_rest > 500U) ? ((uint32_t)init_rest - 500U) : 400U;
  const uint32_t max_cal_rest =
      M_MIN((uint32_t)init_rest + 400U, (uint32_t)ADC_MAX_VALUE);
  for (uint32_t j = 0U; j < count; j++) {
    const uint8_t k = keys[j];
    uint16_t rest = init_rest;
    if (frames > 0U) {
      const uint32_t mean = (sum[j] + (frames >> 1)) / frames;
      if (mean >= min_cal_rest && mean < max_cal_rest) {
        rest = (uint16_t)mean;
      }
    } else {
      rest = key_matrix[k].adc_rest_value;
    }
    key_matrix[k].adc_rest_value = rest;
    adc_cal_rest_value[k] = rest;
    key_matrix[k].adc_filtered = rest;
    adc_ema_q4[k] = (uint32_t)rest << 4;
    key_matrix[k].distance = 0U;
    key_matrix[k].extremum = 0U;
    key_matrix[k].key_dir = KEY_DIR_INACTIVE;
    key_matrix[k].is_pressed = false;
    key_matrix[k].adc_bottom_out_value = matrix_bottom_out_value(k, rest);
  }

  last_scan_frame = analog_frame_count();
  last_drift_ms = timer_read();
  return true;
}

void matrix_disable_rapid_trigger(uint8_t key, bool disable) {
  bitmap_set(rapid_trigger_disabled, key, disable);
}
