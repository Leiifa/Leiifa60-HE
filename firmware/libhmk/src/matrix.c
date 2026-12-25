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

#include "actuation_hd.h"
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

_Static_assert(NUM_KEYS <= 64,
               "matrix.c split 32-bit key masks require NUM_KEYS <= 64");

#if !defined(MATRIX_CALIBRATION_SWAP_MARGIN)
#define MATRIX_CALIBRATION_SWAP_MARGIN 16U
#endif

// Q4 Schmitt rest-gate thresholds (ramp_span is ALWAYS 64 Q4 = 4.0 cnt -> >> 6!)
#define REST_GATE_ENTER_GAMING_Q4 (6 << 4)
#define REST_GATE_EXIT_GAMING_Q4  (4 << 4)
#define REST_BOT_CLAMP_GAMING_Q4  (12 << 4)

#define REST_GATE_ENTER_ANTI_Q4   (11 << 4)
#define REST_GATE_EXIT_ANTI_Q4    (7 << 4)
#define REST_BOT_CLAMP_ANTI_Q4    (36 << 4)

// Exact deterministic same-ADC-channel predecessor table for MAD60 HE V2
// (9x NMUX1308PW, from keyboards/mad60he-v2/keyboard.json mux.matrix) in 0-WS SRAM.
HMK_RAMDATA static uint8_t key_mux_prev[NUM_KEYS] = {
    54U, 15U, 30U, 17U, 32U, 19U, 34U, 35U, 22U, 37U, 24U, 57U, 26U, 27U,  0U, 29U,
    55U, 31U, 43U, 33U, 45U,  7U, 36U, 48U, 38U, 50U, 58U, 40U, 14U, 42U, 16U, 44U,
    18U, 46U, 20U, 47U, 49U, 23U, 39U, 11U, 52U, 28U,  2U,  3U,  4U,  5U,  6U, 56U,
     8U,  9U, 10U, 12U, 60U, 41U, 53U,  1U, 21U, 25U, 51U, 13U, 59U,
};

// RT-3: 128-byte SRAM reciprocal LUT for zero-UDIV bleed_beta_q8 calculation:
// inv64_q16[b] = round(65536 / (b * 64 + 32)), inv64_q16[0] = 0.
HMK_RAMDATA static uint16_t inv64_q16[64] = {
       0U,  683U,  410U,  293U,  228U,  186U,  158U,  137U,
     120U,  108U,   98U,   89U,   82U,   76U,   71U,   66U,
      62U,   59U,   55U,   52U,   50U,   48U,   46U,   44U,
      42U,   40U,   39U,   37U,   36U,   35U,   34U,   33U,
      32U,   31U,   30U,   29U,   28U,   27U,   27U,   26U,
      25U,   25U,   24U,   24U,   23U,   23U,   22U,   22U,
      21U,   21U,   20U,   20U,   20U,   19U,   19U,   19U,
      18U,   18U,   18U,   17U,   17U,   17U,   17U,   16U,
};

// Per-key Endgame DSP v3 state (16 bytes aligned -> lsl #4 indexing)
typedef struct {
  uint16_t ema_q4;
  int16_t cusum_q4;
  int16_t vel_q4;
  int8_t spike_pend;
  uint8_t bleed_flags;   // bit0=armed, bits1..2=env_streak, bits3..4=indep_streak
  uint16_t src_peak;     // Peak filtered predecessor delta since src_f <= 12
  uint16_t bleed_est;    // Tracked capacitive bleed floor (counts)
  uint8_t bleed_beta_q8; // Learned bleed ratio (0..36 = 0%..14.1%)
  uint8_t _pad[3];
} key_dsp_t;

_Static_assert(sizeof(key_dsp_t) == 16U,
               "key_dsp_t must be 16 bytes for power-of-2 indexing");

// RT-4: NEVER apply blind VREFINT scaling to raw ADC (shared-rail phantom press
// trap & 2.09x noise multiplier); use Single-Scan IQR-Gated CM Rail Canceller!
__attribute__((always_inline)) static inline uint16_t
matrix_convert_adc(uint16_t raw) {
#if defined(MATRIX_INVERT_ADC_VALUES)
  return (raw <= (uint16_t)ADC_MAX_VALUE)
             ? (uint16_t)((uint16_t)ADC_MAX_VALUE - raw)
             : 0U;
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

// O(1) pressed-key bitmask (word 0 = keys 0..31, word 1 = keys 32..60)
uint32_t matrix_pressed_mask[2];
bool matrix_active_travel_fast = false;

static key_dsp_t key_dsp[NUM_KEYS];
static uint16_t adc_cal_rest_value[NUM_KEYS];
static uint16_t eff_span_cache[NUM_KEYS];
static uint16_t span_inv_q16[NUM_KEYS];
static int16_t applied_span_delta[NUM_KEYS];
// RT-5: Wrap-immune uint8_t ms countdowns (122 B vs 488 B -> saves 366 B SRAM!)
static uint8_t bottom_guard_ms[NUM_KEYS];
static uint8_t top_guard_ms[NUM_KEYS];
static uint16_t prev_dist_um[NUM_KEYS];
static uint16_t peak_down_um_scan[NUM_KEYS];
static uint16_t peak_up_um_scan[NUM_KEYS];
static uint8_t bot_dwell_cnt[NUM_KEYS];
static uint8_t neg_mag_streak[NUM_KEYS];

static uint32_t rest_gate_open_mask[2];
static uint32_t active_travel_mask[2];
static uint32_t last_drift_ms = 0U;
static uint32_t last_guard_ms = 0U;
static uint8_t drift_pending_mux = 0U;
static int16_t thermal_dt_deci_c = 0; /* Slow PCB delta in 0.1 C [-250, +350] */
static int16_t live_cm_offset = 0;    /* Instantaneous CM rail/GND offset (cnt) */
static bool magnetic_anomaly_detected = false;

// Fast 20 ms post-SUSPEND_OFF thermal baseline resync state
static bool wake_resync_active = false;
static uint32_t wake_resync_start_ms = 0U;

// Static calibration scratch (keeps matrix_recalibrate / reset_keys stack tiny!)
static uint32_t cal_sum[NUM_KEYS];
static uint16_t cal_min_v[NUM_KEYS];
static uint16_t cal_max_v[NUM_KEYS];
static uint16_t cal_run_est[NUM_KEYS];
static uint16_t cal_valid_cnt[NUM_KEYS];
static uint16_t cal_mean_tmp[NUM_KEYS];

// Bitmap for tracking which keys have Rapid Trigger disabled
static bitmap_t rapid_trigger_disabled[] = MAKE_BITMAP(NUM_KEYS);

HMK_RAMFUNC static void matrix_recompute_span_cache(uint32_t i) {
  const uint32_t rest = (uint32_t)key_matrix[i].adc_rest_value;
  const uint32_t raw_bot = (uint32_t)key_matrix[i].adc_bottom_out_value;
  // RT-1 + RT-4B: Normalize against TRUE physical base span modulated by exact
  // NdFeB -0.12%/degC thermal span feedforward (NEVER mutates adc_bottom_out_value!).
  const uint32_t base_span = (raw_bot > rest + 260U) ? (raw_bot - rest) : 260U;
  const int32_t prod = (int32_t)base_span * (int32_t)thermal_dt_deci_c * 31;
  const int32_t span_delta =
      (prod >= 0) ? ((prod + 131072) >> 18) : -((-prod + 131072) >> 18);
  applied_span_delta[i] = (int16_t)span_delta;

  int32_t eff = (int32_t)base_span - span_delta;
  if (eff < 260)
    eff = 260; // RT-1: guarantees (256 << 16) / eff <= 64,528 <= 65,535!
  const uint32_t span = (uint32_t)eff;
  eff_span_cache[i] = (uint16_t)span;

  uint32_t inv =
      (((uint32_t)DISTANCE_LUT_SEGMENTS << 16U) + (span >> 1U)) / span;
  if (inv > 65535U)
    inv = 65535U;
  span_inv_q16[i] = (uint16_t)inv;
}

static void matrix_reset_key_dsp(uint32_t i, uint16_t rest) {
  key_dsp_t *const d = &key_dsp[i];
  d->ema_q4 = (uint16_t)((uint32_t)rest << 4U);
  d->cusum_q4 = 0;
  d->vel_q4 = 0;
  d->spike_pend = 0;
  d->bleed_flags = 1U; /* armed=1, streaks=0 */
  d->src_peak = 0U;
  d->bleed_est = 0U;
  d->bleed_beta_q8 = 0U;
  bottom_guard_ms[i] = 0U;
  top_guard_ms[i] = 0U;
  prev_dist_um[i] = 0U;
  peak_down_um_scan[i] = 0U;
  peak_up_um_scan[i] = 0U;
  bot_dwell_cnt[i] = 0U;
  neg_mag_streak[i] = 0U;
}

void matrix_on_perf_config_changed(void) {
  for (uint32_t i = 0U; i < NUM_KEYS; i++) {
    matrix_recompute_span_cache(i);
  }
}

HMK_RAMFUNC void matrix_apply_thermal_dt_deci_c(int16_t dt_deci_c) {
  if (dt_deci_c < -250)
    dt_deci_c = -250;
  else if (dt_deci_c > 350)
    dt_deci_c = 350;
  if (dt_deci_c == thermal_dt_deci_c)
    return;
  thermal_dt_deci_c = dt_deci_c;
  for (uint32_t i = 0U; i < NUM_KEYS; i++) {
    const uint32_t rest = (uint32_t)key_matrix[i].adc_rest_value;
    const uint32_t raw_bot = (uint32_t)key_matrix[i].adc_bottom_out_value;
    const uint32_t base_span =
        (raw_bot > rest + 260U) ? (raw_bot - rest) : 260U;
    const int32_t prod = (int32_t)base_span * (int32_t)dt_deci_c * 31;
    const int32_t span_delta =
        (prod >= 0) ? ((prod + 131072) >> 18) : -((-prod + 131072) >> 18);
    const int32_t diff = span_delta - (int32_t)applied_span_delta[i];
    // Zero-jitter hysteresis gate: recompute only when span shifts >= 2 cnt
    if (diff >= 2 || diff <= -2) {
      matrix_recompute_span_cache(i);
    }
  }
}

bool matrix_has_magnetic_anomaly(void) { return magnetic_anomaly_detected; }

void matrix_request_wake_resync(void) {
  wake_resync_active = true;
  wake_resync_start_ms = timer_read_fast();
  matrix_pressed_mask[0] = 0U;
  matrix_pressed_mask[1] = 0U;
  active_travel_mask[0] = 0U;
  active_travel_mask[1] = 0U;
  rest_gate_open_mask[0] = 0U;
  rest_gate_open_mask[1] = 0U;
  matrix_active_travel_fast = false;
  for (uint32_t i = 0U; i < NUM_KEYS; i++) {
    key_matrix[i].distance_um = 0U;
    key_matrix[i].extremum_um = 0U;
    key_matrix[i].distance = 0U;
    key_matrix[i].extremum = 0U;
    key_matrix[i].key_dir = KEY_DIR_INACTIVE;
    key_matrix[i].is_pressed = false;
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

HMK_RAMFUNC bool matrix_has_active_travel(void) {
  return matrix_active_travel_fast;
}

HMK_RAMFUNC bool matrix_has_new_frame(void) {
  return analog_has_ready_data_fast();
}

static uint16_t matrix_median_u16(uint16_t *arr, uint32_t n) {
  if (n == 0U)
    return 1000U;
  for (uint32_t a = 1U; a < n; a++) {
    const uint16_t v = arr[a];
    uint32_t b = a;
    while (b > 0U && arr[b - 1U] > v) {
      arr[b] = arr[b - 1U];
      b--;
    }
    arr[b] = v;
  }
  return arr[n >> 1U];
}

void matrix_recalibrate(bool reset_bottom_out_threshold) {
  if (reset_bottom_out_threshold) {
    uint16_t zeros[NUM_KEYS] = {0};
    EECONFIG_WRITE(bottom_out_threshold, zeros);
  }

  const uint16_t init_rest = matrix_safe_initial_rest();
  magnetic_anomaly_detected = false;
  wake_resync_active = false;
  live_cm_offset = 0;
  thermal_dt_deci_c = 0;

  for (uint32_t i = 0U; i < NUM_KEYS; i++) {
    key_matrix[i].adc_filtered = init_rest;
    key_matrix[i].adc_rest_value = init_rest;
    adc_cal_rest_value[i] = init_rest;
    key_matrix[i].adc_bottom_out_value =
        matrix_bottom_out_value((uint8_t)i, init_rest);
    key_matrix[i].distance_um = 0U;
    key_matrix[i].extremum_um = 0U;
    key_matrix[i].distance = 0U;
    key_matrix[i].extremum = 0U;
    key_matrix[i].key_dir = KEY_DIR_INACTIVE;
    key_matrix[i].is_pressed = false;
    matrix_reset_key_dsp(i, init_rest);
    matrix_recompute_span_cache(i);

    cal_sum[i] = 0UL;
    cal_min_v[i] = 0xFFFFU;
    cal_max_v[i] = 0U;
    cal_run_est[i] = 0U;
    cal_valid_cnt[i] = 0U;
    cal_mean_tmp[i] = init_rest;
  }
  rest_gate_open_mask[0] = 0U;
  rest_gate_open_mask[1] = 0U;
  active_travel_mask[0] = 0U;
  active_travel_mask[1] = 0U;
  matrix_pressed_mask[0] = 0U;
  matrix_pressed_mask[1] = 0U;

  // Outlier-immune averaging window: reject single-frame EMI > 32 cnt from
  // running estimate, track min/max spread to catch held/moving keys.
  const uint32_t calibration_start = timer_read();
  const uint32_t warmup_ms = 50U;
  uint32_t prev_frame = analog_frame_count();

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
      const uint16_t v = matrix_convert_adc(adc_bank[i]);
      if (cal_valid_cnt[i] == 0U) {
        cal_run_est[i] = v;
        cal_min_v[i] = v;
        cal_max_v[i] = v;
        cal_sum[i] = v;
        cal_valid_cnt[i] = 1U;
      } else {
        const int32_t d = (int32_t)v - (int32_t)cal_run_est[i];
        if (d >= -32 && d <= 32) {
          cal_sum[i] += v;
          cal_valid_cnt[i]++;
          if (v < cal_min_v[i])
            cal_min_v[i] = v;
          if (v > cal_max_v[i])
            cal_max_v[i] = v;
          /* Gentle running estimate update (1/4) */
          cal_run_est[i] = (uint16_t)((int32_t)cal_run_est[i] + (d >> 2));
        }
      }
    }
  }

  // Compute board-wide median rest to guard against external desk/MagSafe magnets
  const uint32_t min_cal_rest = 400U;
  const uint32_t max_cal_rest = M_MIN((uint32_t)init_rest + 800U, 3500U);
  uint32_t med_n = 0U;
  uint16_t med_buf[NUM_KEYS];
  for (uint32_t i = 0U; i < NUM_KEYS; i++) {
    const uint32_t cnt = cal_valid_cnt[i];
    if (cnt >= 16U && (uint32_t)(cal_max_v[i] - cal_min_v[i]) <= 60U) {
      const uint32_t mean = (cal_sum[i] + (cnt >> 1U)) / cnt;
      if (mean >= min_cal_rest && mean < max_cal_rest) {
        cal_mean_tmp[i] = (uint16_t)mean;
        med_buf[med_n++] = (uint16_t)mean;
        continue;
      }
    }
    cal_mean_tmp[i] = 0U; /* Fallback marker */
  }
  const uint16_t board_median =
      (med_n >= 16U) ? matrix_median_u16(med_buf, med_n) : init_rest;

  for (uint32_t i = 0U; i < NUM_KEYS; i++) {
    uint16_t rest = init_rest;
    if (cal_mean_tmp[i] != 0U) {
      const int32_t dev = (int32_t)cal_mean_tmp[i] - (int32_t)board_median;
      if (dev >= -120 && dev <= 120) {
        rest = cal_mean_tmp[i];
      } else {
        /* RT-8: MagSafe / desk magnet anomaly > +/-120 cnt from board median */
        magnetic_anomaly_detected = true;
        rest = board_median;
      }
    }
    key_matrix[i].adc_rest_value = rest;
    adc_cal_rest_value[i] = rest;
    key_matrix[i].adc_filtered = rest;
    matrix_reset_key_dsp(i, rest);
    key_matrix[i].adc_bottom_out_value =
        matrix_bottom_out_value((uint8_t)i, rest);
    matrix_recompute_span_cache(i);
  }

  matrix_active_travel_fast = false;
  (void)analog_take_ready_mux_mask();
  (void)analog_take_ready_prio_mask();
  drift_pending_mux = 0U;
  last_drift_ms = timer_read();
  last_guard_ms = last_drift_ms;
}

//--------------------------------------------------------------------+
// O(1) Active ADC-Channel Bitmask (4 cycles when idle; 0 Flash calls)
//--------------------------------------------------------------------+

HMK_RAMFUNC static inline uint16_t matrix_active_ch_mask(void) {
  uint16_t ch_mask = 0U;
  uint32_t bits0 = active_travel_mask[0] | matrix_pressed_mask[0];
  while (bits0 != 0U) {
    const uint32_t k = hmk_ctz32(bits0);
    bits0 &= bits0 - 1U;
    const uint8_t ch = analog_key_ch_idx_fast((uint8_t)k);
    if (ch < 16U) {
      ch_mask |= (uint16_t)(1U << ch);
    }
  }
  uint32_t bits1 = active_travel_mask[1] | matrix_pressed_mask[1];
  while (bits1 != 0U) {
    const uint32_t k = 32U + hmk_ctz32(bits1);
    bits1 &= bits1 - 1U;
    const uint8_t ch = analog_key_ch_idx_fast((uint8_t)k);
    if (ch < 16U) {
      ch_mask |= (uint16_t)(1U << ch);
    }
  }
  return ch_mask;
}

/* Cold 5 Hz check: returns true iff ANY OTHER key (k != self_key) sharing
 * the same physical NMUX1308PW ADC channel `ch` currently has active travel.
 * Never allows a key's own non-zero travel to self-block cal_rest recovery! */
HMK_RAMFUNC static bool matrix_other_key_on_ch_active(uint32_t self_key,
                                                      uint8_t ch) {
  if (ch >= 16U)
    return false;
  uint32_t bits0 = active_travel_mask[0] | matrix_pressed_mask[0];
  if (self_key < 32U)
    bits0 &= ~(1UL << self_key);
  while (bits0 != 0U) {
    const uint32_t k = hmk_ctz32(bits0);
    bits0 &= bits0 - 1U;
    if (analog_key_ch_idx_fast((uint8_t)k) == ch)
      return true;
  }
  uint32_t bits1 = active_travel_mask[1] | matrix_pressed_mask[1];
  if (self_key >= 32U)
    bits1 &= ~(1UL << (self_key - 32U));
  while (bits1 != 0U) {
    const uint32_t k = 32U + hmk_ctz32(bits1);
    bits1 &= bits1 - 1U;
    if (analog_key_ch_idx_fast((uint8_t)k) == ch)
      return true;
  }
  return false;
}

//--------------------------------------------------------------------+
// RT-4: Single-Scan IQR-Gated Common-Mode Rail Canceller (0.30 us fast path)
//--------------------------------------------------------------------+

HMK_RAMFUNC static void
matrix_update_live_cm_rail(const volatile uint16_t *adc_bank,
                           uint16_t active_ch) {
  int16_t d[16];
  uint32_t n = 0U, hi = 0U, lo = 0U;
  const int32_t cur = (int32_t)live_cm_offset;

  /* Coprime stride +4 mod 61 spans all 5 rows & 9 ADC channels evenly in 16
   * iterations when idle, while cleanly skipping pressed/perturbed channels. */
  uint32_t k = 0U;
  for (uint32_t step = 0U; step < NUM_KEYS && n < 16U; step++) {
    const uint8_t ch = analog_key_ch_idx_fast((uint8_t)k);
    const bool ch_busy = (ch < 16U) && ((active_ch & (1U << ch)) != 0U);
    if (!key_matrix[k].is_pressed && key_dsp[k].bleed_est == 0U && !ch_busy) {
      const int32_t diff = (int32_t)matrix_convert_adc(adc_bank[k]) -
                           (int32_t)key_matrix[k].adc_rest_value;
      if (diff > cur + 5)
        hi++;
      else if (diff < cur - 5)
        lo++;
      d[n++] = (int16_t)diff;
    }
    k += 4U;
    if (k >= NUM_KEYS)
      k -= NUM_KEYS;
  }
  if (n < 16U)
    return; /* Too many active channels/keys -> hands off! */
  if (cur == 0 && hi < 12U && lo < 12U)
    return; /* 99.99% fast-exit path (~0.30 us, 75% unanimity required) */

  for (uint32_t a = 1U; a < 16U; a++) {
    const int16_t v = d[a];
    uint32_t b = a;
    while (b > 0U && d[b - 1U] > v) {
      d[b] = d[b - 1U];
      b--;
    }
    d[b] = v;
  }
  const int32_t med = ((int32_t)d[7] + (int32_t)d[8]) >> 1;
  const int32_t iqr = (int32_t)d[11] - (int32_t)d[4];

  if (iqr <= 12 && med >= -120 && med <= 120) {
    const int32_t delta = med - cur;
    if (delta >= 6 || delta <= -6) {
      live_cm_offset = (int16_t)med;
    } else if (med >= -2 && med <= 2) {
      live_cm_offset = 0;
    } else {
      live_cm_offset = (int16_t)(cur + (delta >> 2));
    }
  }
}

//--------------------------------------------------------------------+
// Dual-Layer Thermal Drift Compensation (Cold 5 Hz Common-Mode + Per-Key)
//--------------------------------------------------------------------+

HMK_RAMFUNC __attribute__((noinline)) static void
matrix_apply_common_mode_drift(bool snap_all) {
  matrix_apply_thermal_dt_deci_c(analog_thermal_dt_deci_c_fast());

  const uint16_t active_ch = snap_all ? 0U : matrix_active_ch_mask();
  int16_t diffs[NUM_KEYS];
  uint32_t n = 0U;
  const int32_t cm_live = (int32_t)live_cm_offset;
  for (uint32_t k = 0U; k < NUM_KEYS; k++) {
    const uint8_t ch = analog_key_ch_idx_fast((uint8_t)k);
    const bool ch_busy = (ch < 16U) && ((active_ch & (1U << ch)) != 0U);
    if (!key_matrix[k].is_pressed &&
        key_matrix[k].key_dir == KEY_DIR_INACTIVE &&
        key_dsp[k].bleed_est == 0U && !ch_busy) {
      /* True uncompensated sensor offset = adc_filtered + live_cm_offset - cal_rest */
      const int32_t d = (int32_t)key_matrix[k].adc_filtered + cm_live -
                        (int32_t)adc_cal_rest_value[k];
      if (d > -128 && d < 128) {
        diffs[n++] = (int16_t)d;
      }
    }
  }
  if (n < 24U)
    return;

  for (uint32_t a = 1U; a < n; a++) {
    const int16_t v = diffs[a];
    uint32_t b = a;
    while (b > 0U && diffs[b - 1U] > v) {
      diffs[b] = diffs[b - 1U];
      b--;
    }
    diffs[b] = v;
  }

  // Symmetric 25% tail trim -> immune to up to 15 hovered/perturbed keys per side!
  const uint32_t trim = n >> 2U;
  int32_t sum = 0;
  const uint32_t cnt = n - (trim << 1U);
  for (uint32_t a = trim; a < n - trim; a++) {
    sum += diffs[a];
  }
  const int32_t cm = sum / (int32_t)cnt;

  int32_t step = 0;
  if (snap_all) {
    step = cm;
  } else if (cm >= 6 || cm <= -6) {
    step = cm >> 1;
    if (step > 4)
      step = 4;
    else if (step < -4)
      step = -4;
  } else if (cm >= 2) {
    step = 1;
  } else if (cm <= -2) {
    step = -1;
  }
  if (step == 0)
    return;

  /* Smoothly hand off live_cm_offset into rest/cal baselines with zero jump */
  int32_t handoff = 0;
  if (live_cm_offset > 0 && step > 0) {
    handoff = (step <= (int32_t)live_cm_offset) ? step : (int32_t)live_cm_offset;
    live_cm_offset = (int16_t)((int32_t)live_cm_offset - handoff);
  } else if (live_cm_offset < 0 && step < 0) {
    handoff = (step >= (int32_t)live_cm_offset) ? step : (int32_t)live_cm_offset;
    live_cm_offset = (int16_t)((int32_t)live_cm_offset - handoff);
  }

  for (uint32_t k = 0U; k < NUM_KEYS; k++) {
    const int32_t next_cal = (int32_t)adc_cal_rest_value[k] + step;
    const int32_t next_rest = (int32_t)key_matrix[k].adc_rest_value + step;
    if (next_cal >= 400 && next_cal <= 3500 && next_rest >= 400 &&
        next_rest <= 3500) {
      const uint16_t old_span =
          (key_matrix[k].adc_bottom_out_value > key_matrix[k].adc_rest_value)
              ? (uint16_t)(key_matrix[k].adc_bottom_out_value -
                           key_matrix[k].adc_rest_value)
              : 0U;
      adc_cal_rest_value[k] = (uint16_t)next_cal;
      key_matrix[k].adc_rest_value = (uint16_t)next_rest;
      if (handoff != 0) {
        int32_t next_ema = (int32_t)key_dsp[k].ema_q4 + (handoff << 4);
        if (next_ema < 0)
          next_ema = 0;
        else if (next_ema > (int32_t)(ADC_MAX_VALUE << 4))
          next_ema = (int32_t)(ADC_MAX_VALUE << 4);
        key_dsp[k].ema_q4 = (uint16_t)next_ema;
        key_matrix[k].adc_filtered =
            (uint16_t)(((uint32_t)next_ema + 8U) >> 4U);
      }
      const uint16_t min_bot =
          matrix_bottom_out_value((uint8_t)k, (uint16_t)next_rest);
      const uint16_t span_bot = (uint16_t)M_MIN(
          (uint32_t)next_rest + (uint32_t)old_span, (uint32_t)ADC_MAX_VALUE);
      key_matrix[k].adc_bottom_out_value = M_MAX(min_bot, span_bot);
      matrix_recompute_span_cache(k);
    }
  }
}

// D10 (P3b Hovered-Finger Immunity) + RT-8 (Safe MagSafe Recovery):
//   - MUX-PERTURBED GUARD: Never update rest while same-channel mux neighbor
//     is pressed/active or bleed_est > 0 (blocks underdamped m7->m0..m6 op-amp
//     overshoot & bleed transients from poisoning baseline!).
//   - NEGATIVE DRIFT:
//     * Small dips (-14 <= diff <= -2): gentle -1 cnt / 200 ms, capped at
//       cal_rest - MATRIX_DRIFT_DOWN_LIMIT, NEVER mutates adc_cal_rest_value!
//     * Large sustained MagSafe removal (diff < -14 for >= 600 ms quiet):
//       fast -8 cnt / 200 ms recovery and updates adc_cal_rest_value!
//   - POSITIVE DRIFT (diff >= 2):
//     * If old_rest < cal_rest and filt <= cal_rest + 4: ALWAYS recover back UP
//       toward cal_rest (eliminates permanent stuck-lit deadlock!).
//     * Above cal_rest: blocked if gate_open or filt > cal_rest + 4, capped at
//       cal_rest + MATRIX_DRIFT_UP_LIMIT (100% hovered-finger immunity!).
HMK_RAMFUNC static inline void matrix_drift_key_diff(uint32_t i,
                                                     bool mux_perturbed) {
  if (mux_perturbed) {
    neg_mag_streak[i] = 0U;
    return;
  }

  key_state_t *const ks = &key_matrix[i];
  const key_dsp_t *const dsp = &key_dsp[i];
  if (ks->is_pressed || ks->key_dir != KEY_DIR_INACTIVE) {
    neg_mag_streak[i] = 0U;
    return;
  }

  const int32_t vel_abs = (dsp->vel_q4 < 0) ? -dsp->vel_q4 : dsp->vel_q4;
  if (vel_abs >= (4 << 4)) {
    neg_mag_streak[i] = 0U;
    return;
  }

  const uint16_t cal_rest = adc_cal_rest_value[i];
  const uint16_t old_rest = ks->adc_rest_value;
  const uint16_t filt = ks->adc_filtered;
  const int32_t diff = (int32_t)filt - (int32_t)old_rest;
  int32_t step = 0;
  bool update_cal = false;

  if (diff <= -2) {
    if (diff < -(int32_t)MATRIX_DRIFT_DOWN_LIMIT || neg_mag_streak[i] >= 3U) {
      if (neg_mag_streak[i] < 3U) {
        neg_mag_streak[i]++;
      }
      if (neg_mag_streak[i] >= 3U) {
        step = diff >> 1;
        if (step < -8)
          step = -8;
        else if (step == 0)
          step = -1;
        update_cal = true;
      }
    } else {
      neg_mag_streak[i] = 0U;
      if ((int32_t)old_rest >
          (int32_t)cal_rest - (int32_t)MATRIX_DRIFT_DOWN_LIMIT) {
        step = -1;
      }
    }
  } else {
    neg_mag_streak[i] = 0U;
    if (diff >= 2) {
      const int32_t diff_from_cal = (int32_t)filt - (int32_t)cal_rest;
      if (old_rest < cal_rest && diff_from_cal <= 4) {
        /* Always recover back UP toward calibrated rest (never deadlocked!) */
        step = 1;
      } else {
        const uint32_t word = i >> 5U;
        const uint32_t bit = 1UL << (i & 31U);
        const bool gate_open =
            ((rest_gate_open_mask[word] & bit) != 0U) || (ks->distance_um > 0U);
        if (!gate_open && diff_from_cal <= 4 &&
            (int32_t)old_rest <
                (int32_t)cal_rest + (int32_t)MATRIX_DRIFT_UP_LIMIT) {
          step = 1;
        }
      }
    }
  }
  if (step == 0)
    return;

  const int32_t next_rest = (int32_t)old_rest + step;
  if (next_rest >= 400 && next_rest <= 3500) {
    const uint16_t old_span =
        (ks->adc_bottom_out_value > old_rest)
            ? (uint16_t)(ks->adc_bottom_out_value - old_rest)
            : 260U;
    ks->adc_rest_value = (uint16_t)next_rest;
    if (update_cal && step < 0 && next_rest < (int32_t)cal_rest) {
      adc_cal_rest_value[i] = (uint16_t)next_rest;
    }
    const uint16_t min_bot =
        matrix_bottom_out_value((uint8_t)i, (uint16_t)next_rest);
    const uint16_t span_bot = (uint16_t)M_MIN(
        (uint32_t)next_rest + (uint32_t)old_span, (uint32_t)ADC_MAX_VALUE);
    ks->adc_bottom_out_value = M_MAX(min_bot, span_bot);
    matrix_recompute_span_cache(i);
  }
}

//--------------------------------------------------------------------+
// Endgame DSP v3 Hot-Path Key Processor (0-WS .ramfunc, Zero UDIV)
//--------------------------------------------------------------------+

typedef struct {
  const volatile uint16_t *adc_bank;
  uint32_t prio_mask[2];
  int32_t bot_clamp_q4;
  int16_t cm_offset;
  uint8_t profile;
  bool anti_touch;
  bool hyper_on;
  bool suppress_press;
} matrix_scan_ctx_t;

HMK_RAMFUNC __attribute__((noinline)) static void
matrix_process_key_active(uint32_t i, const matrix_scan_ctx_t *const ctx,
                          int32_t ema_q4, int32_t err_q4,
                          int32_t gate_exit_q4, bool is_prio_key,
                          bool ht_other_key);

HMK_RAMFUNC __attribute__((noinline)) static void
matrix_process_key(uint32_t i, const matrix_scan_ctx_t *const ctx,
                   bool do_drift) {
  const uint32_t word = i >> 5U;
  const uint32_t bit = 1UL << (i & 31U);
  key_state_t *const ks = &key_matrix[i];
  key_dsp_t *const dsp = &key_dsp[i];

  const uint16_t raw = matrix_convert_adc(ctx->adc_bank[i]);
  int32_t adj_i = (int32_t)raw - (int32_t)ctx->cm_offset;
  if (adj_i < 0)
    adj_i = 0;
  else if (adj_i > (int32_t)ADC_MAX_VALUE)
    adj_i = (int32_t)ADC_MAX_VALUE;
  const uint16_t adj_adc = (uint16_t)adj_i;

  const uint16_t rest = ks->adc_rest_value;
  uint8_t prev_k = analog_get_prev_key_for_fast((uint8_t)i);
  if (prev_k >= NUM_KEYS || prev_k == (uint8_t)i)
    prev_k = key_mux_prev[i];
  if (prev_k == (uint8_t)i)
    prev_k = 0xFFU;
  uint16_t src_f = 0U;
  if (prev_k < NUM_KEYS) {
    const uint16_t prev_rest = key_matrix[prev_k].adc_rest_value;
    const uint16_t prev_filt = key_matrix[prev_k].adc_filtered;
    const uint16_t prev_raw = matrix_convert_adc(ctx->adc_bank[prev_k]);
    const uint16_t sf_filt =
        (prev_filt > prev_rest) ? (uint16_t)(prev_filt - prev_rest) : 0U;
    const uint16_t sf_raw =
        (prev_raw > prev_rest) ? (uint16_t)(prev_raw - prev_rest) : 0U;
    src_f = (sf_raw > sf_filt) ? sf_raw : sf_filt;
  }

  const bool gate_open = ((rest_gate_open_mask[word] & bit) != 0U);

  // Ultra-fast Rest-Quiet Fast-Exit (~35 cyc, 100% bit-identical to full rest
  // filter path -> pulls Idle CPU from 38.6% down to < 20%!).
  if (__builtin_expect(!gate_open && !ks->is_pressed &&
                           ks->distance_um == 0U &&
                           ks->key_dir == KEY_DIR_INACTIVE &&
                           dsp->spike_pend == 0 && dsp->bleed_est == 0U &&
                           src_f <= 12U && !do_drift && !ctx->suppress_press,
                       1)) {
    const int32_t raw_diff = (int32_t)adj_adc - (int32_t)rest;
    if (__builtin_expect(raw_diff >= -3 && raw_diff <= 3, 1)) {
      const int32_t rest_q4 = (int32_t)rest << 4;
      int32_t ema_q4 = (int32_t)dsp->ema_q4;
      const int32_t ema_diff = ema_q4 - rest_q4;
      if (__builtin_expect(ema_diff >= -32 && ema_diff <= 32, 1)) {
        const int32_t err_q4 = ((int32_t)adj_adc << 4) - ema_q4;
        const int32_t step_q4 =
            (err_q4 >= 0) ? ((err_q4 + 4) >> 3) : -((-err_q4 + 4) >> 3);
        ema_q4 += step_q4;
        int32_t cusum_q4 = (((int32_t)dsp->cusum_q4 * 3) >> 2) + err_q4;
        if (cusum_q4 > 24000)
          cusum_q4 = 24000;
        else if (cusum_q4 < -24000)
          cusum_q4 = -24000;
        dsp->ema_q4 = (uint16_t)ema_q4;
        dsp->cusum_q4 = (int16_t)cusum_q4;
        dsp->vel_q4 = 0;
        dsp->src_peak = 0U;
        dsp->bleed_beta_q8 = 0U;
        dsp->bleed_flags = 1U;
        ks->adc_filtered = (uint16_t)(((uint32_t)ema_q4 + 8U) >> 4U);
        return;
      }
    }
  }

  // 0. RT-3: EMI-Immune Peak-Tracking Frozen-Hold Mux-Bleed Shield (Zero UDIV)
  const uint16_t raw_d = (adj_adc > rest) ? (uint16_t)(adj_adc - rest) : 0U;
  if (src_f <= 12U) {
    dsp->bleed_est = 0U;
    dsp->bleed_beta_q8 = 0U;
    dsp->src_peak = 0U;
    dsp->bleed_flags =
        (!ks->is_pressed && ks->distance_um == 0U) ? 1U : 0U;
  } else {
    const uint16_t env = (uint16_t)((src_f >> 3U) + 6U);
    uint8_t armed = dsp->bleed_flags & 1U;
    uint8_t env_s = (uint8_t)((dsp->bleed_flags >> 1U) & 3U);
    uint8_t ind_s = (uint8_t)((dsp->bleed_flags >> 3U) & 3U);

    if (armed) {
      if (raw_d > env) {
        if (++env_s >= 2U) {
          armed = 0U;
          dsp->bleed_est = 0U;
          env_s = 0U;
          ind_s = 0U;
        }
      } else {
        env_s = 0U;
        if (src_f > dsp->src_peak) {
          dsp->src_peak = src_f;
          ind_s = 0U;
          if (raw_d >= 4U && raw_d > dsp->bleed_est) {
            dsp->bleed_est = raw_d;
            if (src_f >= 64U) {
              const uint32_t bq8 =
                  ((uint32_t)dsp->bleed_est *
                       (uint32_t)inv64_q16[src_f >> 6U] +
                   128U) >>
                  8U;
              dsp->bleed_beta_q8 = (bq8 > 36U) ? 36U : (uint8_t)bq8;
            }
          }
        } else if ((uint32_t)src_f + 4U < (uint32_t)dsp->src_peak) {
          dsp->src_peak = src_f;
          ind_s = 0U;
          const uint16_t scaled = (uint16_t)(
              ((uint32_t)src_f * (uint32_t)dsp->bleed_beta_q8 + 128U) >> 8U);
          if (dsp->bleed_est > env)
            dsp->bleed_est = env;
          if (dsp->bleed_est > scaled)
            dsp->bleed_est = scaled;
        } else {
          if (raw_d > (uint16_t)(dsp->bleed_est + 8U)) {
            if (++ind_s >= 3U) {
              armed = 0U;
              ind_s = 0U;
            }
          } else {
            ind_s = 0U;
          }
        }
      }
    } else {
      if ((uint32_t)src_f + 4U < (uint32_t)dsp->src_peak) {
        dsp->src_peak = src_f;
        const uint16_t scaled = (uint16_t)(
            ((uint32_t)src_f * (uint32_t)dsp->bleed_beta_q8 + 128U) >> 8U);
        if (dsp->bleed_est > scaled)
          dsp->bleed_est = scaled;
      }
      if (dsp->bleed_est > env)
        dsp->bleed_est = env;
      if (dsp->bleed_est > raw_d)
        dsp->bleed_est = raw_d;
    }
    dsp->bleed_flags = (uint8_t)(armed | (env_s << 1U) | (ind_s << 3U));
  }

  /* Never let bleed subtraction push corr_adc below rest (blocks runaway
   * negative drift ratcheting on transient peaks or resting thermal noise!). */
  const uint16_t eff_bleed =
      (dsp->bleed_est <= raw_d) ? dsp->bleed_est : raw_d;
  const uint16_t corr_adc = (uint16_t)(adj_adc - eff_bleed);

  // 1. RT-6: Span-Adaptive Innovation & Rest Gates + Endgame DSP v3 Filter
  const bool is_prio_key =
      ctx->hyper_on && ((ctx->prio_mask[word] & bit) != 0U);
  const bool ht_other_key = ctx->hyper_on && !is_prio_key;
  const uint32_t key_span = (uint32_t)eff_span_cache[i];
  uint32_t base_gate_cnt;
  if (is_prio_key) {
    base_gate_cnt = key_span >> 8U;
    if (base_gate_cnt < 5U)
      base_gate_cnt = 5U;
    else if (base_gate_cnt > 12U)
      base_gate_cnt = 12U;
  } else if (ht_other_key) {
    base_gate_cnt = key_span >> 6U;
    if (base_gate_cnt < 10U)
      base_gate_cnt = 10U;
    else if (base_gate_cnt > 24U)
      base_gate_cnt = 24U;
  } else {
    base_gate_cnt = key_span >> 7U;
    if (base_gate_cnt < 6U)
      base_gate_cnt = 6U;
    else if (base_gate_cnt > 18U)
      base_gate_cnt = 18U;
  }
  const int32_t base_gate_q4 = (int32_t)(base_gate_cnt << 4U);

  uint32_t ge_cnt = ((key_span + 100U) * 328U) >> 16U;
  if (ge_cnt < 4U)
    ge_cnt = 4U;
  else if (ge_cnt > 7U)
    ge_cnt = 7U;
  const int32_t gate_enter_q4 = ctx->anti_touch ? (int32_t)((ge_cnt + 5U) << 4U)
                                                : (int32_t)(ge_cnt << 4U);
  const int32_t gate_exit_q4 = ctx->anti_touch
                                   ? (int32_t)((ge_cnt + 1U) << 4U)
                                   : (int32_t)((ge_cnt - 2U) << 4U);

  const int32_t raw_q4 = (int32_t)corr_adc << 4;
  const int32_t rest_q4 = (int32_t)rest << 4;
  int32_t ema_q4 = (int32_t)dsp->ema_q4;
  int32_t cusum_q4 = (int32_t)dsp->cusum_q4;
  int32_t vel_q4 = (int32_t)dsp->vel_q4;

  const int32_t err_q4 = raw_q4 - ema_q4;
  const int32_t innov_q4 = raw_q4 - (ema_q4 + vel_q4);
  const int32_t abs_innov = (innov_q4 < 0) ? -innov_q4 : innov_q4;
  const int32_t abs_vel = (vel_q4 < 0) ? -vel_q4 : vel_q4;
  const int32_t gate_q4 = base_gate_q4 + (abs_vel << 1);
  const int8_t err_sign = (err_q4 > 0) ? 1 : ((err_q4 < 0) ? -1 : 0);

  const int8_t req_confirm =
      (ctx->anti_touch && !gate_open && abs_innov >= (20 << 4)) ? 2 : 1;
  const bool same_sign = (err_sign > 0 && dsp->spike_pend > 0) ||
                         (err_sign < 0 && dsp->spike_pend < 0);
  const int8_t prev_streak =
      (dsp->spike_pend < 0) ? (int8_t)(-dsp->spike_pend) : dsp->spike_pend;
  const int8_t cur_streak = same_sign ? (int8_t)(prev_streak + 1) : 1;

  if (abs_innov > gate_q4 && cur_streak <= req_confirm) {
    dsp->spike_pend = (int8_t)(err_sign * cur_streak);
  } else {
    const int32_t abs_err = (err_q4 < 0) ? -err_q4 : err_q4;
    if (same_sign && prev_streak >= req_confirm &&
        abs_err > (base_gate_q4 >> 1)) {
      dsp->spike_pend = 0;
      ema_q4 = raw_q4;
      cusum_q4 = err_q4;
      vel_q4 = err_q4 >> 1;
    } else {
      dsp->spike_pend = 0;
      if ((vel_q4 > 0 && err_q4 < 0) || (vel_q4 < 0 && err_q4 > 0)) {
        vel_q4 = 0;
        cusum_q4 = err_q4;
      } else {
        cusum_q4 = ((cusum_q4 * 3) >> 2) + err_q4;
      }

      if (!gate_open) {
        const int32_t rest_hi = ctx->anti_touch ? (24 << 4) : (22 << 4);
        const int32_t rest_mid = ctx->anti_touch ? (20 << 4) : (16 << 4);
        int32_t step_q4;
        if (cusum_q4 >= rest_hi && ema_q4 >= rest_q4 + (3 << 4)) {
          step_q4 = (err_q4 * 3 + 2) >> 2;
          vel_q4 = (vel_q4 + (step_q4 >> 1)) >> 1;
        } else if (cusum_q4 >= rest_mid && ema_q4 >= rest_q4 + (3 << 4)) {
          step_q4 = (err_q4 + 1) >> 1;
          vel_q4 = 0;
        } else {
          step_q4 =
              (err_q4 >= 0) ? ((err_q4 + 4) >> 3) : -((-err_q4 + 4) >> 3);
          vel_q4 = 0;
        }
        ema_q4 += step_q4;
      } else {
        const int32_t abs_c = (cusum_q4 < 0) ? -cusum_q4 : cusum_q4;
        const int32_t c_hi = is_prio_key ? (15 << 4) : (14 << 4);
        const int32_t c_mid = is_prio_key ? (11 << 4) : (10 << 4);
        const int32_t c_lo = is_prio_key ? (9 << 4) : (8 << 4);
        int32_t step_q4;
        if (abs_c >= c_hi) {
          step_q4 = (err_q4 >= 0) ? ((err_q4 * 7 + 4) >> 3)
                                  : -((-err_q4 * 7 + 4) >> 3);
          int32_t lead_q4 = 0;
          if ((err_q4 > 0 && vel_q4 > 0) || (err_q4 < 0 && vel_q4 < 0)) {
            lead_q4 = vel_q4 >> 2;
            if (lead_q4 > (2 << 4))
              lead_q4 = (2 << 4);
            else if (lead_q4 < -(2 << 4))
              lead_q4 = -(2 << 4);
          }
          ema_q4 += step_q4 + lead_q4;
          vel_q4 = ((vel_q4 * 3) + step_q4) >> 2;
        } else if (abs_c >= c_mid) {
          step_q4 = (err_q4 >= 0) ? ((err_q4 * 5 + 4) >> 3)
                                  : -((-err_q4 * 5 + 4) >> 3);
          ema_q4 += step_q4;
          vel_q4 = (vel_q4 + step_q4) >> 1;
        } else if (abs_c >= c_lo) {
          step_q4 =
              (err_q4 >= 0) ? ((err_q4 + 2) >> 2) : -((-err_q4 + 2) >> 2);
          ema_q4 += step_q4;
          vel_q4 >>= 1;
        } else {
          step_q4 =
              (err_q4 >= 0) ? ((err_q4 + 4) >> 3) : -((-err_q4 + 4) >> 3);
          ema_q4 += step_q4;
          vel_q4 = 0;
        }
      }
    }
  }

  // RT-2: Unconditional signed 16-bit saturation across ALL branches!
  if (ema_q4 < 0)
    ema_q4 = 0;
  else if (ema_q4 > (int32_t)(ADC_MAX_VALUE << 4))
    ema_q4 = (int32_t)(ADC_MAX_VALUE << 4);
  if (cusum_q4 > 24000)
    cusum_q4 = 24000;
  else if (cusum_q4 < -24000)
    cusum_q4 = -24000;
  if (vel_q4 > 8192)
    vel_q4 = 8192;
  else if (vel_q4 < -8192)
    vel_q4 = -8192;

  dsp->ema_q4 = (uint16_t)ema_q4;
  dsp->cusum_q4 = (int16_t)cusum_q4;
  dsp->vel_q4 = (int16_t)vel_q4;

  const uint16_t new_adc_filtered = (uint16_t)(((uint32_t)ema_q4 + 8U) >> 4U);
  ks->adc_filtered = new_adc_filtered;

  if (__builtin_expect(do_drift, 0)) {
    const uint8_t ch = analog_key_ch_idx_fast((uint8_t)i);
    const bool ch_busy = matrix_other_key_on_ch_active(i, ch);
    const bool mux_perturbed = (src_f > 12U) || (dsp->bleed_est > 0U) || ch_busy;
    matrix_drift_key_diff(i, mux_perturbed);
  }

  // Suppress actuation during brief 20 ms post-SUSPEND_OFF thermal resync
  if (__builtin_expect(ctx->suppress_press, 0)) {
    return;
  }

  // 2. Q4 Schmitt Rest Gate + RT-5 Physical Micron-Velocity Top-Out Guard (6 ms)
  const int32_t cur_rest_q4 = (int32_t)ks->adc_rest_value << 4;
  bool next_gate_open = gate_open;
  if (!gate_open) {
    if (ema_q4 >= cur_rest_q4 + gate_enter_q4) {
      next_gate_open = true;
      peak_up_um_scan[i] = 0U;
    }
  } else {
    if (ema_q4 <= cur_rest_q4 + gate_exit_q4) {
      next_gate_open = false;
      const uint16_t vel_thresh_um =
          is_prio_key ? 6U : (ht_other_key ? 40U : 19U);
      if (peak_up_um_scan[i] >= vel_thresh_um) {
        top_guard_ms[i] = 6U;
      }
      peak_up_um_scan[i] = 0U;
      peak_down_um_scan[i] = 0U;
    }
  }
  if (next_gate_open != gate_open) {
    if (next_gate_open)
      rest_gate_open_mask[word] |= bit;
    else
      rest_gate_open_mask[word] &= ~bit;
  }

  // Tier 0 Idle Fast Path: skip LUT, bottom-out dwell, and RT when at rest!
  if (!next_gate_open && ks->distance_um == 0U && !ks->is_pressed &&
      ks->key_dir == KEY_DIR_INACTIVE) {
    bot_dwell_cnt[i] = 0U;
    prev_dist_um[i] = 0U;
    if (__builtin_expect((active_travel_mask[word] & bit) != 0U, 0)) {
      active_travel_mask[word] &= ~bit;
    }
    return;
  }

  matrix_process_key_active(i, ctx, ema_q4, err_q4, gate_exit_q4, is_prio_key,
                            ht_other_key);
}

HMK_RAMFUNC __attribute__((noinline)) static void
matrix_process_key_active(uint32_t i, const matrix_scan_ctx_t *const ctx,
                          int32_t ema_q4, int32_t err_q4,
                          int32_t gate_exit_q4, bool is_prio_key,
                          bool ht_other_key) {
  const uint32_t word = i >> 5U;
  const uint32_t bit = 1UL << (i & 31U);
  key_state_t *const ks = &key_matrix[i];
  const bool next_gate_open = ((rest_gate_open_mask[word] & bit) != 0U);
  const uint16_t new_adc_filtered = ks->adc_filtered;
  const uint16_t cur_rest = ks->adc_rest_value;
  const int32_t cur_rest_q4 = (int32_t)cur_rest << 4;

  // 3. 20 ms Sustained-Dwell Bottom-Out Learning (settled < 4 cnt/scan)
  const uint16_t cur_bot = ks->adc_bottom_out_value;
  const uint16_t saved_span = eeconfig->bottom_out_threshold[i];
  const uint16_t cur_live_span =
      (cur_bot > cur_rest) ? (uint16_t)(cur_bot - cur_rest) : 0U;
  const bool already_expanding =
      (saved_span == 0U) || (cur_live_span > saved_span);
  const uint16_t expand_margin =
      already_expanding ? (uint16_t)MATRIX_CALIBRATION_EPSILON
                        : (uint16_t)MATRIX_CALIBRATION_SWAP_MARGIN;
  const int32_t abs_err_q4 = (err_q4 < 0) ? -err_q4 : err_q4;
  if (__builtin_expect((uint32_t)new_adc_filtered >=
                               (uint32_t)cur_bot + (uint32_t)expand_margin &&
                           abs_err_q4 < (4 << 4),
                       0)) {
    if (bot_dwell_cnt[i] < 90U) {
      bot_dwell_cnt[i]++;
    } else {
      const uint16_t diff = (uint16_t)(new_adc_filtered - cur_bot);
      const uint16_t step = (uint16_t)M_MAX(1U, (uint32_t)(diff >> 3U));
      ks->adc_bottom_out_value =
          (uint16_t)M_MIN((uint32_t)cur_bot + step, (uint32_t)ADC_MAX_VALUE);
      matrix_recompute_span_cache(i);
      bot_dwell_cnt[i] = 75U;
    }
  } else {
    bot_dwell_cnt[i] = 0U;
  }

  // 4. 0-WS SRAM Micron LUT Conversion + Clamp-Only Bottom Deadband
  // RT-4B: Use thermally adjusted eff_span_cache[i] for eff_bot_q4!
  const uint8_t cidx = switch_types_curve_idx((uint8_t)i);
  const uint16_t *const lut = distance_luts_um_table[cidx];
  const uint16_t max_um = curve_max_um[cidx];
  const uint32_t span_q4 = (uint32_t)eff_span_cache[i] << 4U;
  const uint32_t eff_bot_q4 =
      (span_q4 > (uint32_t)ctx->bot_clamp_q4 + (64U << 4U))
          ? (span_q4 - (uint32_t)ctx->bot_clamp_q4)
          : span_q4;

  uint16_t dist_um;
  if (!next_gate_open || ema_q4 <= cur_rest_q4) {
    dist_um = 0U;
  } else {
    const uint32_t delta_q4 = (uint32_t)(ema_q4 - cur_rest_q4);
    if (delta_q4 >= eff_bot_q4) {
      dist_um = max_um;
    } else {
      const uint32_t ramp_end_q4 = (uint32_t)gate_exit_q4 + 64U;
      if (delta_q4 < ramp_end_q4) {
        const uint32_t um_end = (uint32_t)matrix_delta_q4_to_um(
            ramp_end_q4, span_inv_q16[i], lut);
        dist_um = (uint16_t)((um_end * (delta_q4 - (uint32_t)gate_exit_q4) +
                              32U) >>
                             6U);
      } else {
        dist_um = matrix_delta_q4_to_um(delta_q4, span_inv_q16[i], lut);
      }
    }
  }
  ks->distance_um = dist_um;
  ks->distance = matrix_um_to_u8(dist_um, cidx);

  // 5. RT-5: Physical Micron-Velocity Tracking + Wrap-Immune Bottom-Out Guard
  const uint16_t vel_thresh_um =
      is_prio_key ? 6U : (ht_other_key ? 40U : 19U);
  const int32_t d_um_step = (int32_t)dist_um - (int32_t)prev_dist_um[i];
  prev_dist_um[i] = dist_um;
  if (d_um_step > (int32_t)peak_down_um_scan[i])
    peak_down_um_scan[i] = (uint16_t)d_um_step;
  if (-d_um_step > (int32_t)peak_up_um_scan[i])
    peak_up_um_scan[i] = (uint16_t)(-d_um_step);

  if (dist_um >= (uint16_t)(max_um - 120U)) {
    if (peak_down_um_scan[i] >= vel_thresh_um && bottom_guard_ms[i] == 0U) {
      bottom_guard_ms[i] = 8U;
      peak_down_um_scan[i] = 0U;
    }
  } else if (dist_um < (uint16_t)(max_um - 400U) && peak_down_um_scan[i] > 0U) {
    peak_down_um_scan[i] =
        (peak_down_um_scan[i] > 1U) ? (uint16_t)(peak_down_um_scan[i] - 1U) : 0U;
  }

  // 6. True Micron Actuation (RT-7 switch-swap clamp) & Symmetric RT
  const actuation_hd_um_t act_cfg = actuation_hd_get_um(ctx->profile, (uint8_t)i);
  uint16_t act = (act_cfg.act_um >= 10U) ? act_cfg.act_um : 10U;
  if (act > (uint16_t)(max_um - 50U))
    act = (uint16_t)(max_um - 50U);
  const uint16_t eff_act =
      (top_guard_ms[i] > 0U && act < 200U) ? 200U : act;

  if (bitmap_get(rapid_trigger_disabled, i) || (act_cfg.rt_down_um == 0U)) {
    const uint16_t hyst =
        (act > 160U) ? 80U : (uint16_t)M_MAX(15U, (uint32_t)(act >> 1U));
    const uint16_t rel_pt = (uint16_t)(act - hyst);
    ks->key_dir = KEY_DIR_INACTIVE;
    if (ks->is_pressed) {
      if (dist_um <= rel_pt)
        ks->is_pressed = false;
    } else {
      if (dist_um >= eff_act)
        ks->is_pressed = true;
    }
  } else {
    const uint16_t eff_rt_dn =
        (act_cfg.rt_down_um >= 5U) ? act_cfg.rt_down_um : 5U;
    uint16_t eff_rt_up =
        (act_cfg.rt_up_um >= 5U) ? act_cfg.rt_up_um : eff_rt_dn;
    const uint16_t reset_thresh =
        act_cfg.continuous
            ? 0U
            : ((act > eff_rt_dn) ? (uint16_t)(act - eff_rt_dn) : 0U);

    const uint8_t rem_ms = bottom_guard_ms[i];
    if (rem_ms > 0U && ks->extremum_um >= (uint16_t)(max_um - 150U)) {
      const uint16_t guard_um =
          (rem_ms >= 4U) ? 300U : (uint16_t)((uint32_t)rem_ms * 75U);
      if (guard_um > eff_rt_up)
        eff_rt_up = guard_um;
    }

    switch (ks->key_dir) {
    case KEY_DIR_INACTIVE:
      if (dist_um >= eff_act) {
        ks->extremum_um = dist_um;
        ks->extremum = ks->distance;
        ks->key_dir = KEY_DIR_DOWN;
        ks->is_pressed = true;
      }
      break;

    case KEY_DIR_DOWN:
      if (dist_um == 0U ||
          ((uint32_t)dist_um + (uint32_t)eff_rt_up <=
           (uint32_t)ks->extremum_um)) {
        ks->extremum_um = dist_um;
        ks->extremum = ks->distance;
        ks->is_pressed = false;
        ks->key_dir =
            (dist_um <= reset_thresh) ? KEY_DIR_INACTIVE : KEY_DIR_UP;
      } else if (dist_um > ks->extremum_um) {
        ks->extremum_um = dist_um;
        ks->extremum = ks->distance;
      }
      break;

    case KEY_DIR_UP:
      if (dist_um <= reset_thresh) {
        ks->extremum_um = dist_um;
        ks->extremum = ks->distance;
        ks->key_dir = KEY_DIR_INACTIVE;
        ks->is_pressed = false;
      } else if ((uint32_t)ks->extremum_um + (uint32_t)eff_rt_dn <=
                 (uint32_t)dist_um) {
        ks->extremum_um = dist_um;
        ks->extremum = ks->distance;
        ks->key_dir = KEY_DIR_DOWN;
        ks->is_pressed = true;
      } else if (dist_um < ks->extremum_um) {
        ks->extremum_um = dist_um;
        ks->extremum = ks->distance;
      }
      break;

    default:
      break;
    }
  }

  if (ks->is_pressed) {
    matrix_pressed_mask[word] |= bit;
  } else {
    matrix_pressed_mask[word] &= ~bit;
  }

  if (dist_um >= 50U || ks->is_pressed || ks->key_dir != KEY_DIR_INACTIVE) {
    active_travel_mask[word] |= bit;
  } else {
    active_travel_mask[word] &= ~bit;
  }
}

HMK_RAMFUNC bool matrix_scan(void) {
  const uint8_t ready_mux = analog_take_ready_mux_mask_fast();
  const uint8_t ready_prio = analog_take_ready_prio_mask_fast();
  if ((ready_mux | ready_prio) == 0U)
    return false;

  const uint32_t now_ms = timer_read_fast();
  // RT-5: Wrap-safe 1 ms decrement of uint8_t guard countdowns
  const uint32_t dt_ms = now_ms - last_guard_ms;
  if (__builtin_expect(dt_ms > 0U, 0)) {
    const uint8_t dec = (dt_ms > 255U) ? 255U : (uint8_t)dt_ms;
    for (uint32_t k = 0U; k < NUM_KEYS; k++) {
      if (bottom_guard_ms[k] > 0U)
        bottom_guard_ms[k] = (bottom_guard_ms[k] > dec)
                                 ? (uint8_t)(bottom_guard_ms[k] - dec)
                                 : 0U;
      if (top_guard_ms[k] > 0U)
        top_guard_ms[k] = (top_guard_ms[k] > dec)
                              ? (uint8_t)(top_guard_ms[k] - dec)
                              : 0U;
    }
    last_guard_ms = now_ms;
  }

  if (__builtin_expect(wake_resync_active, 0)) {
    if ((now_ms - wake_resync_start_ms) >= 20U) {
      matrix_apply_common_mode_drift(true);
      wake_resync_active = false;
    }
  } else if (__builtin_expect((now_ms - last_drift_ms) >=
                                  MATRIX_DRIFT_INTERVAL_MS,
                              0)) {
    last_drift_ms = now_ms;
    matrix_apply_common_mode_drift(false);
    drift_pending_mux = 0xFFU;
  }

  const volatile uint16_t *const adc_bank = analog_read_bank_ptr_fast();
  // RT-4: Run Single-Scan IQR-Gated CM Rail Canceller once per full BG sweep
  if ((ready_mux & 0x80U) != 0U) {
    matrix_update_live_cm_rail(adc_bank, matrix_active_ch_mask());
  }

#if defined(MAD60HE_V2_RGB_ENABLED) && MAD60HE_V2_RGB_ENABLED
  const bool tachyon_on = rgb_is_tachyon_active_fast();
#else
  const bool tachyon_on = false;
#endif
  const bool anti_touch = perf_config_anti_touch_fast();
  const bool hyper_on = tachyon_on && perf_config_hyper_tachyon_fast();

  matrix_scan_ctx_t ctx;
  ctx.adc_bank = adc_bank;
  ctx.profile = eeconfig->current_profile;
  ctx.cm_offset = live_cm_offset;
  ctx.anti_touch = anti_touch;
  ctx.hyper_on = hyper_on;
  ctx.suppress_press = wake_resync_active;
  if (hyper_on) {
    ctx.prio_mask[0] = perf_prio_mask_lo;
    ctx.prio_mask[1] = perf_prio_mask_hi;
  } else {
    ctx.prio_mask[0] = 0U;
    ctx.prio_mask[1] = 0U;
  }
  ctx.bot_clamp_q4 =
      anti_touch ? REST_BOT_CLAMP_ANTI_Q4 : REST_BOT_CLAMP_GAMING_Q4;

  uint32_t prio_done_mask[2] = {0U, 0U};
  uint32_t prio_bits = (uint32_t)ready_prio;
  while (prio_bits != 0U) {
    const uint32_t s = hmk_ctz32(prio_bits);
    prio_bits &= prio_bits - 1U;
    uint8_t pcount = 0U;
    const uint8_t *const pkeys =
        analog_prio_plan_keys_fast((uint8_t)s, &pcount);
    for (uint32_t j = 0U; j < pcount; j++) {
      const uint32_t k = (uint32_t)pkeys[j];
      prio_done_mask[k >> 5U] |= (1UL << (k & 31U));
      matrix_process_key(k, &ctx, false);
    }
  }

  uint32_t mux_bits = (uint32_t)ready_mux;
  while (mux_bits != 0U) {
    const uint32_t m = hmk_ctz32(mux_bits);
    const uint8_t m_bit = (uint8_t)(1U << m);
    mux_bits &= mux_bits - 1U;
    const bool do_drift = (drift_pending_mux & m_bit) != 0U;
    drift_pending_mux &= (uint8_t)~m_bit;

    uint8_t kcount = 0U;
    const uint8_t *const mkeys = analog_mux_keys_fast((uint8_t)m, &kcount);
    for (uint32_t j = 0U; j < kcount; j++) {
      const uint32_t k = (uint32_t)mkeys[j];
      // Fix #4: NEVER double-filter a priority key in the same scan; if
      // do_drift is due, run only the lightweight per-key differential drift!
      if (ready_prio != 0U &&
          ((prio_done_mask[k >> 5U] & (1UL << (k & 31U))) != 0U)) {
        if (__builtin_expect(do_drift, 0)) {
          const uint8_t ch = analog_key_ch_idx_fast((uint8_t)k);
          const bool ch_busy = matrix_other_key_on_ch_active(k, ch);
          matrix_drift_key_diff(k, (key_dsp[k].bleed_est > 0U) || ch_busy);
        }
        continue;
      }
      matrix_process_key(k, &ctx, do_drift);
    }
  }

  matrix_active_travel_fast =
      ((active_travel_mask[0] | active_travel_mask[1]) != 0U);
  return true;
}

bool matrix_reset_keys_bottom_out(const uint8_t *keys, uint8_t count) {
  if (count == 0U || count > NUM_KEYS)
    return false;

  // Use static scratch instead of 366 B on stack (protects stack headroom!)
  memcpy(cal_mean_tmp, eeconfig->bottom_out_threshold, sizeof(cal_mean_tmp));

  for (uint32_t j = 0U; j < count; j++) {
    const uint8_t k = keys[j];
    if (k >= NUM_KEYS)
      return false;
    cal_mean_tmp[k] = 0U;
    cal_sum[j] = 0UL;
    cal_min_v[j] = 0xFFFFU;
    cal_max_v[j] = 0U;
    cal_run_est[j] = 0U;
    cal_valid_cnt[j] = 0U;
  }

  if (!EECONFIG_WRITE(bottom_out_threshold, cal_mean_tmp))
    return false;

  const uint32_t start = timer_read();
  const uint32_t warmup_ms = 40U;
  const uint32_t duration_ms = 160U;
  uint32_t prev_frame = analog_frame_count();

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
      const uint16_t v = matrix_convert_adc(adc_bank[keys[j]]);
      if (cal_valid_cnt[j] == 0U) {
        cal_run_est[j] = v;
        cal_min_v[j] = v;
        cal_max_v[j] = v;
        cal_sum[j] = v;
        cal_valid_cnt[j] = 1U;
      } else {
        const int32_t d = (int32_t)v - (int32_t)cal_run_est[j];
        if (d >= -32 && d <= 32) {
          cal_sum[j] += v;
          cal_valid_cnt[j]++;
          if (v < cal_min_v[j])
            cal_min_v[j] = v;
          if (v > cal_max_v[j])
            cal_max_v[j] = v;
          cal_run_est[j] = (uint16_t)((int32_t)cal_run_est[j] + (d >> 2));
        }
      }
    }
  }

  const uint16_t init_rest = matrix_safe_initial_rest();
  const uint32_t min_cal_rest = 400U;
  const uint32_t max_cal_rest = M_MIN((uint32_t)init_rest + 800U, 3500U);
  for (uint32_t j = 0U; j < count; j++) {
    const uint8_t k = keys[j];
    const uint32_t word = (uint32_t)k >> 5U;
    const uint32_t bit = 1UL << ((uint32_t)k & 31U);
    uint16_t rest = key_matrix[k].adc_rest_value;
    const uint32_t cnt = cal_valid_cnt[j];
    if (cnt >= 16U && (uint32_t)(cal_max_v[j] - cal_min_v[j]) <= 40U) {
      const uint32_t mean = (cal_sum[j] + (cnt >> 1U)) / cnt;
      if (mean >= min_cal_rest && mean < max_cal_rest) {
        rest = (uint16_t)mean;
      }
    }
    key_matrix[k].adc_rest_value = rest;
    adc_cal_rest_value[k] = rest;
    key_matrix[k].adc_filtered = rest;
    key_matrix[k].distance_um = 0U;
    key_matrix[k].extremum_um = 0U;
    key_matrix[k].distance = 0U;
    key_matrix[k].extremum = 0U;
    key_matrix[k].key_dir = KEY_DIR_INACTIVE;
    key_matrix[k].is_pressed = false;
    matrix_reset_key_dsp(k, rest);
    key_matrix[k].adc_bottom_out_value = matrix_bottom_out_value(k, rest);
    matrix_recompute_span_cache(k);
    rest_gate_open_mask[word] &= ~bit;
    active_travel_mask[word] &= ~bit;
    matrix_pressed_mask[word] &= ~bit;
  }

  matrix_active_travel_fast =
      ((active_travel_mask[0] | active_travel_mask[1]) != 0U);
  (void)analog_take_ready_mux_mask();
  (void)analog_take_ready_prio_mask();
  drift_pending_mux = 0U;
  last_drift_ms = timer_read();
  return true;
}

HMK_RAMFUNC void matrix_disable_rapid_trigger(uint8_t key, bool disable) {
  bitmap_set(rapid_trigger_disabled, key, disable);
}
