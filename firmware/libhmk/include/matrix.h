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

#pragma once

#include "common.h"

//--------------------------------------------------------------------+
// Key Matrix Configuration
//--------------------------------------------------------------------+

#if !defined(MATRIX_CALIBRATION_DURATION)
// Duration of the calibration process in milliseconds
#define MATRIX_CALIBRATION_DURATION 500
#endif

#if !defined(MATRIX_EMA_ALPHA_EXPONENT)
#define MATRIX_EMA_ALPHA_EXPONENT 4
#endif

#if !defined(MATRIX_CALIBRATION_EPSILON)
#define MATRIX_CALIBRATION_EPSILON 5
#endif

#if !defined(MATRIX_REST_DEADBAND)
#define MATRIX_REST_DEADBAND 6U
#endif

#if !defined(MATRIX_BOTTOM_DEADBAND)
#define MATRIX_BOTTOM_DEADBAND 12U
#endif

#if !defined(MATRIX_MED_DELTA_COUNTS)
#define MATRIX_MED_DELTA_COUNTS 6U
#endif

#if !defined(MATRIX_FAST_DELTA_COUNTS)
#define MATRIX_FAST_DELTA_COUNTS 16U
#endif

#if !defined(MATRIX_DRIFT_INTERVAL_MS)
#define MATRIX_DRIFT_INTERVAL_MS 200U
#endif

#if !defined(MATRIX_DRIFT_UP_LIMIT)
#define MATRIX_DRIFT_UP_LIMIT 10U
#endif

#if !defined(MATRIX_DRIFT_DOWN_LIMIT)
#define MATRIX_DRIFT_DOWN_LIMIT 10U
#endif

//--------------------------------------------------------------------+
// Key Matrix
//--------------------------------------------------------------------+

typedef enum {
  KEY_DIR_INACTIVE = 0,
  KEY_DIR_DOWN,
  KEY_DIR_UP,
} key_dir_t;

// 16-byte power-of-two aligned key state (lsl #4 indexing instead of mul #10)
typedef struct {
  // Rounded filtered ADC value (Q4 >> 4) for telemetry & drift
  uint16_t adc_filtered;
  // ADC value when the key is fully released
  uint16_t adc_rest_value;
  // ADC value when the key is fully pressed
  uint16_t adc_bottom_out_value;
  // True physical travel distance in microns (0..4000 um)
  uint16_t distance_um;
  // Rapid Trigger extremum in microns (0..4000 um)
  uint16_t extremum_um;
  // Legacy 0..255 projected travel distance (for 0x05, rgb_engine)
  uint8_t distance;
  // Legacy 0..255 projected extremum
  uint8_t extremum;
  // Current key travel direction
  uint8_t key_dir;
  // Whether the key is pressed
  bool is_pressed;
  uint8_t _pad[2];
} key_state_t;

_Static_assert(sizeof(key_state_t) == 16U,
               "key_state_t must be 16 bytes for power-of-2 indexing");

// Key matrix
extern key_state_t key_matrix[NUM_KEYS];

// O(1) pressed-key bitmask (word 0 = keys 0..31, word 1 = keys 32..60)
extern uint32_t matrix_pressed_mask[2];
extern bool matrix_active_travel_fast;

__attribute__((always_inline)) static inline bool
matrix_has_active_travel_fast(void) {
  return matrix_active_travel_fast;
}

//--------------------------------------------------------------------+
// Key Matrix API
//--------------------------------------------------------------------+

void matrix_init(void);
void matrix_recalibrate(bool reset_bottom_out_threshold);
bool matrix_reset_keys_bottom_out(const uint8_t *keys, uint8_t count);
void matrix_reset_bottom_out_ram(void);
void matrix_refresh_bottom_out_ram(void);
bool matrix_scan(void);
bool matrix_has_active_travel(void);
void matrix_on_perf_config_changed(void);
bool matrix_has_new_frame(void);
void matrix_disable_rapid_trigger(uint8_t key, bool disable);

/**
 * @brief Request a fast 20 ms post-sleep common-mode thermal baseline resync
 *        (suppresses false wake presses after long SUSPEND_OFF periods).
 */
void matrix_request_wake_resync(void);

/**
 * @brief Update slow PCB-temperature delta (0.1 degC, clamped [-250, +350])
 *        for NdFeB -0.12%/degC span feedforward (never mutates base bottom-out).
 */
void matrix_apply_thermal_dt_deci_c(int16_t dt_deci_c);

/**
 * @brief Return true if boot calibration detected a strong magnetic anomaly
 *        (e.g. MagSafe/desk magnet > +/-120 cnt from board median rest).
 */
bool matrix_has_magnetic_anomaly(void);
