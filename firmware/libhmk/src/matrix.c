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
#include "perf_config.h"
#if defined(MAD60HE_V2_RGB_ENABLED) && MAD60HE_V2_RGB_ENABLED
#include "rgb_engine.h"
#endif
#include "switch_types.h"
#include "tusb.h"

_Static_assert(NUM_KEYS <= 64, "matrix.c uint64_t key masks require NUM_KEYS <= 64");

/* Schmitt-triggered continuous rest gate parameters (Bug #1):
 * - Gaming default (anti_touch == 0): enter=6, exit=4, smooth ramp 4..12
 * - Anti-touch ON  (anti_touch == 1): enter=12, exit=8, smooth ramp 8..20 */
#define REST_GATE_ENTER_GAMING 6U
#define REST_GATE_EXIT_GAMING  4U
#define REST_RAMP_END_GAMING   12U

#define REST_GATE_ENTER_ANTI   12U
#define REST_GATE_EXIT_ANTI    8U
#define REST_RAMP_END_ANTI     20U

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
  return (v >= 400U && v <= 3000U) ? v : 1000U;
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
// 2-slot raw history per key for 3-sample median spike rejection at rest
static uint16_t adc_raw_prev1[NUM_KEYS];
static uint16_t adc_raw_prev2[NUM_KEYS];

__attribute__((always_inline)) static inline uint16_t
matrix_median3_u16(uint16_t a, uint16_t b, uint16_t c) {
  if (a > b) {
    uint16_t t = a;
    a = b;
    b = t;
  }
  if (b > c) {
    uint16_t t = b;
    b = c;
    c = t;
  }
  if (a > b) {
    uint16_t t = a;
    a = b;
    b = t;
  }
  return b;
}
// Calibrated rest baseline per key (caps upward idle rest-drift)
static uint16_t adc_cal_rest_value[NUM_KEYS];
// Precomputed effective bottom-out & Q20 reciprocal span (zero UDIV in active loop)
static uint16_t effective_bottom_cache[NUM_KEYS];
static uint32_t span_inv_q20[NUM_KEYS];
// Per-key Schmitt rest-gate open state (1 = open / ramp active, 0 = closed)
static uint64_t rest_gate_open_mask = 0ULL;
// Per-key active travel bitmask (handles per-mux scanning accurately)
static uint64_t active_travel_mask = 0ULL;
// Timestamp (ms) of last gentle idle rest-drift update + per-mux pending mask
static uint32_t last_drift_ms = 0U;
static uint8_t drift_pending_mux = 0U;
// True whenever any key currently has active travel
static bool active_travel_any = false;

// Bitmap for tracking which keys have Rapid Trigger disabled
static bitmap_t rapid_trigger_disabled[] = MAKE_BITMAP(NUM_KEYS);

static void matrix_recompute_span_cache(uint32_t i) {
  const uint32_t rest = (uint32_t)key_matrix[i].adc_rest_value;
  const uint32_t raw_bot = (uint32_t)key_matrix[i].adc_bottom_out_value;
  const uint32_t enter =
      perf_config_anti_touch() ? REST_GATE_ENTER_ANTI : REST_GATE_ENTER_GAMING;
  const uint32_t gate = rest + enter;
  const uint32_t eff_bot =
      (raw_bot > gate + (uint32_t)MATRIX_BOTTOM_DEADBAND + 64U)
          ? (raw_bot - (uint32_t)MATRIX_BOTTOM_DEADBAND)
          : raw_bot;
  effective_bottom_cache[i] = (uint16_t)eff_bot;
  if (eff_bot > rest) {
    const uint32_t span = eff_bot - rest;
    span_inv_q20[i] =
        (((uint32_t)(DISTANCE_LUT_SIZE - 1U) << 20U) + (span >> 1U)) / span;
  } else {
    span_inv_q20[i] = 0U;
  }
}

void matrix_on_perf_config_changed(void) {
  for (uint32_t i = 0U; i < NUM_KEYS; i++) {
    matrix_recompute_span_cache(i);
  }
}

void matrix_init(void) { matrix_recalibrate(false); }

void matrix_reset_bottom_out_ram(void) {
  const uint16_t init_bot = matrix_safe_initial_bottom_out();
  for (uint32_t i = 0U; i < NUM_KEYS; i++) {
    key_matrix[i].adc_bottom_out_value = (uint16_t)M_MIN(
        (uint32_t)key_matrix[i].adc_rest_value + (uint32_t)init_bot,
        (uint32_t)ADC_MAX_VALUE);
    matrix_recompute_span_cache(i);
  }
}

void matrix_refresh_bottom_out_ram(void) {
  for (uint32_t i = 0U; i < NUM_KEYS; i++) {
    const uint16_t min_bot =
        matrix_bottom_out_value((uint8_t)i, key_matrix[i].adc_rest_value);
    key_matrix[i].adc_bottom_out_value =
        (uint16_t)M_MAX(key_matrix[i].adc_bottom_out_value, min_bot);
    matrix_recompute_span_cache(i);
  }
}

bool matrix_has_active_travel(void) { return active_travel_any; }

bool matrix_has_new_frame(void) { return analog_has_ready_data(); }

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
    adc_raw_prev1[i] = init_rest;
    adc_raw_prev2[i] = init_rest;
    matrix_recompute_span_cache(i);
  }
  rest_gate_open_mask = 0ULL;
  active_travel_mask = 0ULL;

  // Average fresh full-board ADC frames across the calibration window instead
  // of latching to the single lowest noise dip.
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

  // Bug #2: widened calibration acceptance window (min=400, max=min(init+800, 3500))
  const uint32_t min_cal_rest = 400U;
  const uint32_t max_cal_rest = M_MIN((uint32_t)init_rest + 800U, 3500U);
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
    adc_raw_prev1[i] = rest;
    adc_raw_prev2[i] = rest;
    key_matrix[i].adc_bottom_out_value =
        matrix_bottom_out_value((uint8_t)i, rest);
    matrix_recompute_span_cache(i);
  }

  active_travel_any = false;
  (void)analog_take_ready_mux_mask();
  (void)analog_take_ready_prio_mask();
  drift_pending_mux = 0U;
  last_drift_ms = timer_read();
}

__attribute__((always_inline)) static inline void matrix_process_key(
    uint32_t i,
    const volatile uint16_t *adc_bank,
    bool do_drift,
    uint64_t raptor_mask,
    bool tachyon_on,
    bool hyper_on,
    uint64_t prio_mask,
    uint32_t gate_enter,
    uint32_t gate_exit,
    uint32_t ramp_end_off,
    uint32_t ramp_span) {
  const uint64_t bit = (1ULL << i);
  const uint16_t raw = matrix_convert_adc(adc_bank[i]);
  const uint16_t raw_med =
      matrix_median3_u16(raw, adc_raw_prev1[i], adc_raw_prev2[i]);
  adc_raw_prev2[i] = adc_raw_prev1[i];
  adc_raw_prev1[i] = raw;

  // Travel-adaptive constant-lag EMA (osu! stream filter):
  // - At rest: 3-sample median spike killer + 1/8 quiet smoothing with smooth
  //   breakout (1/4 >= 4 cnt, 1/2 >= 8 cnt) — zero 1/1 snap into rest noise.
  // - Active travel:
  //     * Hyper-Tachyon priority keys (12-21 kHz): constant 1/4 active
  //     * Normal / Tachyon: constant 1/2 active (1/1 snap >= 6 cnt Tachyon / >= 8 cnt normal)
  const bool at_rest = (key_matrix[i].distance == 0U &&
                        key_matrix[i].key_dir == KEY_DIR_INACTIVE);
  const uint16_t sample = at_rest ? raw_med : raw;
  const int32_t target_q4 = (int32_t)sample << 4;
  int32_t cur_q4 = (int32_t)adc_ema_q4[i];
  const int32_t err_q4 = target_q4 - cur_q4;
  const uint32_t abs_err_q4 = (uint32_t)(err_q4 < 0 ? -err_q4 : err_q4);

  int32_t step_q4;
  if (at_rest) {
    if (abs_err_q4 >= (8U << 4)) {
      step_q4 = (err_q4 >= 0) ? ((err_q4 + 1) >> 1) : -((-err_q4 + 1) >> 1);
    } else if (abs_err_q4 >= (4U << 4)) {
      step_q4 = (err_q4 >= 0) ? ((err_q4 + 2) >> 2) : -((-err_q4 + 2) >> 2);
    } else {
      step_q4 = (err_q4 >= 0) ? ((err_q4 + 4) >> 3) : -((-err_q4 + 4) >> 3);
    }
  } else if (hyper_on && ((prio_mask & bit) != 0ULL)) {
    step_q4 = (err_q4 >= 0) ? ((err_q4 + 2) >> 2) : -((-err_q4 + 2) >> 2);
  } else {
    const uint32_t snap_thr = tachyon_on ? (6U << 4) : (8U << 4);
    if (abs_err_q4 >= snap_thr) {
      step_q4 = err_q4;
    } else {
      step_q4 = (err_q4 >= 0) ? ((err_q4 + 1) >> 1) : -((-err_q4 + 1) >> 1);
    }
  }
  cur_q4 += step_q4;
  if (cur_q4 < 0)
    cur_q4 = 0;
  adc_ema_q4[i] = (uint32_t)cur_q4;

  const uint16_t new_adc_filtered = (uint16_t)((adc_ema_q4[i] + 8U) >> 4);
  key_matrix[i].adc_filtered = new_adc_filtered;

  // Gentle idle rest-baseline drift tracking (Bug #3 fixed: update cal anchor
  // during downward drift until drop <= MATRIX_DRIFT_DOWN_LIMIT).
  if (__builtin_expect(do_drift, 0) && !key_matrix[i].is_pressed &&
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
      if (drop > (uint16_t)MATRIX_DRIFT_DOWN_LIMIT &&
          abs_err_q4 < (8U << 4)) {
        new_rest = (uint16_t)(old_rest - M_MIN(drop, (uint16_t)4U));
        if (new_rest < adc_cal_rest_value[i]) {
          adc_cal_rest_value[i] = new_rest;
        }
      } else if (drop >= 2U && old_rest > min_rest &&
                 abs_err_q4 < (4U << 4)) {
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
      matrix_recompute_span_cache(i);
    }
  }

  // Tier 0: idle fast path placed ABOVE bottom-out expansion!
  const uint16_t rest = key_matrix[i].adc_rest_value;
  const bool gate_open = ((rest_gate_open_mask & bit) != 0ULL);
  const uint32_t fast_thresh = gate_open ? gate_exit : (gate_enter - 1U);
  if ((uint32_t)new_adc_filtered <= (uint32_t)rest + fast_thresh &&
      key_matrix[i].distance == 0U &&
      !key_matrix[i].is_pressed &&
      key_matrix[i].key_dir == KEY_DIR_INACTIVE) {
    rest_gate_open_mask &= ~bit;
    active_travel_mask &= ~bit;
    return;
  }

  // Expand bottom-out gently ONLY when settled at bottom-out (abs_err < 16).
  const uint16_t saved_span = eeconfig->bottom_out_threshold[i];
  const uint16_t cur_bot = key_matrix[i].adc_bottom_out_value;
  const uint16_t cur_live_span =
      (cur_bot > rest) ? (uint16_t)(cur_bot - rest) : 0U;
  const bool already_expanding =
      (saved_span == 0U) || (cur_live_span > saved_span);
  const uint16_t expand_margin =
      already_expanding ? (uint16_t)MATRIX_CALIBRATION_EPSILON
                        : (uint16_t)MATRIX_CALIBRATION_SWAP_MARGIN;
  if (__builtin_expect((uint32_t)new_adc_filtered >=
                           (uint32_t)cur_bot + (uint32_t)expand_margin &&
                           abs_err_q4 < (16U << 4),
                       0)) {
    const uint16_t diff = (uint16_t)(new_adc_filtered - cur_bot);
    const uint16_t step = (uint16_t)M_MAX((uint32_t)1U, (uint32_t)(diff >> 2));
    key_matrix[i].adc_bottom_out_value =
        (uint16_t)M_MIN((uint32_t)cur_bot + step, (uint32_t)ADC_MAX_VALUE);
    matrix_recompute_span_cache(i);
  }

  // Bug #1: Schmitt-triggered continuous rest gate with smooth linear ramp
  // from (rest + gate_exit) into the LUT curve at (rest + ramp_end_off).
  const uint16_t effective_bottom = effective_bottom_cache[i];
  const uint32_t exit_abs = (uint32_t)rest + gate_exit;
  const uint32_t enter_abs = (uint32_t)rest + gate_enter;

  bool next_gate_open = gate_open;
  if (!gate_open) {
    if ((uint32_t)new_adc_filtered >= enter_abs) {
      next_gate_open = true;
    }
  } else {
    if ((uint32_t)new_adc_filtered <= exit_abs) {
      next_gate_open = false;
    }
  }
  if (next_gate_open) {
    rest_gate_open_mask |= bit;
  } else {
    rest_gate_open_mask &= ~bit;
  }

  if (!next_gate_open || (uint32_t)effective_bottom <= exit_abs) {
    key_matrix[i].distance = 0U;
  } else if (new_adc_filtered >= effective_bottom) {
    key_matrix[i].distance = 255U;
  } else {
#if defined(MATRIX_RAPTOR_KEY_MASK)
    const uint8_t *const lut =
        (((raptor_mask >> i) & 1ULL) != 0ULL) ? distance_lut_raptor
                                              : distance_lut;
#else
    const uint8_t *const lut = distance_lut;
#endif
    const uint32_t delta = (uint32_t)new_adc_filtered - (uint32_t)rest;
    const uint32_t inv = span_inv_q20[i];
    if (delta < ramp_end_off) {
      // Smooth linear ramp from rest+gate_exit (0) into LUT at rest+ramp_end_off
      uint32_t end_idx = (ramp_end_off * inv) >> 20U;
      if (end_idx >= (uint32_t)DISTANCE_LUT_SIZE) {
        end_idx = (uint32_t)DISTANCE_LUT_SIZE - 1U;
      }
      const uint32_t lut_at_end = (uint32_t)lut[end_idx];
      const uint32_t ramp_pos = delta - gate_exit;
      // Avoid UDIV: ramp_span is either 8 (gaming) or 12 (anti-touch).
      if (ramp_span == 8U) {
        key_matrix[i].distance = (uint8_t)((lut_at_end * ramp_pos + 4U) >> 3U);
      } else {
        key_matrix[i].distance =
            (uint8_t)(((lut_at_end * ramp_pos + 6U) * 5462U) >> 16U);
      }
    } else {
      uint32_t idx = (delta * inv) >> 20U;
      if (idx >= (uint32_t)DISTANCE_LUT_SIZE) {
        idx = (uint32_t)DISTANCE_LUT_SIZE - 1U;
      }
      key_matrix[i].distance = lut[idx];
    }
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
        key_matrix[i].extremum = key_matrix[i].distance;
        key_matrix[i].key_dir = KEY_DIR_DOWN;
        key_matrix[i].is_pressed = true;
      }
      break;

    case KEY_DIR_DOWN:
      if (key_matrix[i].distance <= reset_point) {
        key_matrix[i].extremum = key_matrix[i].distance;
        key_matrix[i].key_dir = KEY_DIR_INACTIVE;
        key_matrix[i].is_pressed = false;
      } else if ((uint32_t)key_matrix[i].distance + (uint32_t)rt_up <=
                 (uint32_t)key_matrix[i].extremum) {
        key_matrix[i].extremum = key_matrix[i].distance;
        key_matrix[i].key_dir = KEY_DIR_UP;
        key_matrix[i].is_pressed = false;
      } else if (key_matrix[i].distance > key_matrix[i].extremum) {
        key_matrix[i].extremum = key_matrix[i].distance;
      }
      break;

    case KEY_DIR_UP:
      if (key_matrix[i].distance <= reset_point) {
        key_matrix[i].extremum = key_matrix[i].distance;
        key_matrix[i].key_dir = KEY_DIR_INACTIVE;
        key_matrix[i].is_pressed = false;
      } else if ((uint32_t)key_matrix[i].extremum + (uint32_t)rt_down <=
                 (uint32_t)key_matrix[i].distance) {
        key_matrix[i].extremum = key_matrix[i].distance;
        key_matrix[i].key_dir = KEY_DIR_DOWN;
        key_matrix[i].is_pressed = true;
      } else if (key_matrix[i].distance < key_matrix[i].extremum) {
        key_matrix[i].extremum = key_matrix[i].distance;
      }
      break;

    default:
      break;
    }
  }

  if (key_matrix[i].distance >= 4U || key_matrix[i].is_pressed ||
      key_matrix[i].key_dir != KEY_DIR_INACTIVE) {
    active_travel_mask |= bit;
  } else {
    active_travel_mask &= ~bit;
  }
}

__attribute__((section(".ramfunc"), optimize("O2"))) bool matrix_scan(void) {
  // Tier 0: Per-mux immediate processing — process each mux group (6-9 keys)
  // and/or each completed Hyper-Tachyon priority mux step immediately as DMA
  // completes (never over-filtering priority keys from unrelated steps).
  const uint8_t ready_mux = analog_take_ready_mux_mask();
  const uint8_t ready_prio = analog_take_ready_prio_mask();
  if (ready_mux == 0U && ready_prio == 0U)
    return false;

  const uint32_t now_ms = timer_read();
  if ((now_ms - last_drift_ms) >= MATRIX_DRIFT_INTERVAL_MS) {
    last_drift_ms = now_ms;
    drift_pending_mux = 0xFFU;
  }

  const volatile uint16_t *const adc_bank = analog_read_bank_ptr();
#if defined(MATRIX_RAPTOR_KEY_MASK)
  const uint64_t raptor_mask = switch_types_raptor_mask();
#else
  const uint64_t raptor_mask = 0ULL;
#endif
#if defined(MAD60HE_V2_RGB_ENABLED) && MAD60HE_V2_RGB_ENABLED
  const bool tachyon_on = rgb_is_tachyon_active();
#else
  const bool tachyon_on = false;
#endif
  const bool anti_touch = perf_config_anti_touch();
  const bool hyper_on = tachyon_on && perf_config_hyper_tachyon();
  const uint64_t prio_mask = hyper_on ? perf_config_priority_mask() : 0ULL;

  const uint32_t gate_enter =
      anti_touch ? REST_GATE_ENTER_ANTI : REST_GATE_ENTER_GAMING;
  const uint32_t gate_exit =
      anti_touch ? REST_GATE_EXIT_ANTI : REST_GATE_EXIT_GAMING;
  const uint32_t ramp_end_off =
      anti_touch ? REST_RAMP_END_ANTI : REST_RAMP_END_GAMING;
  const uint32_t ramp_span = ramp_end_off - gate_exit;

  uint64_t prio_done_mask = 0ULL;
  uint32_t prio_bits = (uint32_t)ready_prio;
  while (prio_bits != 0U) {
    const uint32_t s = (uint32_t)__builtin_ctz(prio_bits);
    prio_bits &= prio_bits - 1U;
    uint8_t pcount = 0U;
    const uint8_t *const pkeys = analog_prio_plan_keys((uint8_t)s, &pcount);
    for (uint32_t j = 0U; j < pcount; j++) {
      const uint32_t k = (uint32_t)pkeys[j];
      prio_done_mask |= (1ULL << k);
      matrix_process_key(k, adc_bank, false, raptor_mask, tachyon_on, hyper_on,
                         prio_mask, gate_enter, gate_exit, ramp_end_off,
                         ramp_span);
    }
  }

  uint32_t mux_bits = (uint32_t)ready_mux;
  while (mux_bits != 0U) {
    const uint32_t m = (uint32_t)__builtin_ctz(mux_bits);
    const uint8_t m_bit = (uint8_t)(1U << m);
    mux_bits &= mux_bits - 1U;
    const bool do_drift = (drift_pending_mux & m_bit) != 0U;
    drift_pending_mux &= (uint8_t)~m_bit;

    uint8_t kcount = 0U;
    const uint8_t *const mkeys = analog_mux_keys((uint8_t)m, &kcount);
    for (uint32_t j = 0U; j < kcount; j++) {
      const uint32_t k = (uint32_t)mkeys[j];
      if (!do_drift && ((prio_done_mask >> k) & 1ULL) != 0ULL) {
        continue;
      }
      matrix_process_key(k, adc_bank, do_drift, raptor_mask, tachyon_on,
                         hyper_on, prio_mask, gate_enter, gate_exit,
                         ramp_end_off, ramp_span);
    }
  }

  active_travel_any = (active_travel_mask != 0ULL);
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

  // Bug #2: widened calibration acceptance window (min=400, max=min(init+800, 3500))
  const uint16_t init_rest = matrix_safe_initial_rest();
  const uint32_t min_cal_rest = 400U;
  const uint32_t max_cal_rest = M_MIN((uint32_t)init_rest + 800U, 3500U);
  for (uint32_t j = 0U; j < count; j++) {
    const uint8_t k = keys[j];
    const uint64_t bit = (1ULL << k);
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
    adc_raw_prev1[k] = rest;
    adc_raw_prev2[k] = rest;
    key_matrix[k].distance = 0U;
    key_matrix[k].extremum = 0U;
    key_matrix[k].key_dir = KEY_DIR_INACTIVE;
    key_matrix[k].is_pressed = false;
    key_matrix[k].adc_bottom_out_value = matrix_bottom_out_value(k, rest);
    matrix_recompute_span_cache(k);
    rest_gate_open_mask &= ~bit;
    active_travel_mask &= ~bit;
  }

  active_travel_any = (active_travel_mask != 0ULL);
  (void)analog_take_ready_mux_mask();
  (void)analog_take_ready_prio_mask();
  drift_pending_mux = 0U;
  last_drift_ms = timer_read();
  return true;
}

void matrix_disable_rapid_trigger(uint8_t key, bool disable) {
  bitmap_set(rapid_trigger_disabled, key, disable);
}
