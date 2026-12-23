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
// Exponent of the alpha parameter of the exponential moving average (EMA)
// filter used to smooth the ADC values. Higher values will result in smoother
// but slower changes in the filtered ADC values. The alpha parameter is used in
// the formula: y_n = alpha * x_n + (1 - alpha) * y_{n-1}
#define MATRIX_EMA_ALPHA_EXPONENT 4
#endif

#if !defined(MATRIX_CALIBRATION_EPSILON)
// Minimum change in ADC values required to update the calibration values. This
// is used to mitigate the inconsistency of the Hall effect sensors.
#define MATRIX_CALIBRATION_EPSILON 5
#endif

#if !defined(MATRIX_REST_DEADBAND)
// Rest noise floor in ADC counts (~0.02 mm at 6 counts) to guarantee 0.00 mm
// stability at rest without affecting light actuations.
#define MATRIX_REST_DEADBAND 6U
#endif

#if !defined(MATRIX_BOTTOM_DEADBAND)
// Bottom-out deadband in ADC counts (~0.09 mm near magnet) so held full presses
// lock cleanly at 255 (4.00 mm) without finger-pressure wobble.
#define MATRIX_BOTTOM_DEADBAND 40U
#endif

#if !defined(MATRIX_MED_DELTA_COUNTS)
// ADC delta threshold (counts) above which adaptive EMA switches to alpha=1/4
#define MATRIX_MED_DELTA_COUNTS 6U
#endif

#if !defined(MATRIX_FAST_DELTA_COUNTS)
// ADC delta threshold (counts) above which adaptive EMA switches to alpha=1/2
#define MATRIX_FAST_DELTA_COUNTS 16U
#endif

#if !defined(MATRIX_DRIFT_INTERVAL_MS)
// Interval (ms) between gentle rest-baseline drift updates when keys are idle
#define MATRIX_DRIFT_INTERVAL_MS 200U
#endif

#if !defined(MATRIX_DRIFT_UP_LIMIT)
// Maximum upward rest-drift window (counts) so intentional light hovers are
// never absorbed into the rest baseline (~0.05 mm at 14 counts).
#define MATRIX_DRIFT_UP_LIMIT 14U
#endif

//--------------------------------------------------------------------+
// Key Matrix
//--------------------------------------------------------------------+

typedef enum {
  KEY_DIR_INACTIVE = 0,
  KEY_DIR_DOWN,
  KEY_DIR_UP,
} key_dir_t;

// Key state
typedef struct {
  // Filtered ADC value
  uint16_t adc_filtered;
  // ADC value when the key is fully released
  uint16_t adc_rest_value;
  // ADC value when the key is fully pressed
  uint16_t adc_bottom_out_value;

  // Key travel distance (0-255)
  uint8_t distance;
  // Last extremum point of the key travel distance (0-255)
  uint8_t extremum;
  // Current key travel direction
  uint8_t key_dir;
  // Whether the key is pressed
  bool is_pressed;
} key_state_t;

// Key matrix
extern key_state_t key_matrix[NUM_KEYS];

//--------------------------------------------------------------------+
// Key Matrix API
//--------------------------------------------------------------------+

/**
 * @brief Initialize the key matrix module
 *
 * @return None
 */
void matrix_init(void);

/**
 * @brief Restart the calibration process
 *
 * This function will block until the calibration process is complete.
 *
 * @param reset_bottom_out_threshold Whether to reset the saved bottom-out
 * threshold as well
 *
 * @return None
 */
void matrix_recalibrate(bool reset_bottom_out_threshold);

/**
 * @brief Reset learned bottom-out thresholds for a subset of keys without
 * affecting other keys or blocking for full-board rest calibration.
 *
 * @param keys Array of 0-indexed key indices
 * @param count Number of entries in `keys`
 * @return true if persistent config write succeeded
 */
bool matrix_reset_keys_bottom_out(const uint8_t *keys, uint8_t count);

/**
 * @brief Reset RAM bottom-out baselines for all keys to rest + initial
 * bottom-out threshold (used during factory reset without full blocking cal).
 *
 * @return None
 */
void matrix_reset_bottom_out_ram(void);

/**
 * @brief Refresh RAM bottom-out baselines for all keys after calibration
 * parameters change, raising each key's floor to at least rest + configured
 * threshold without discarding deeper learned bottom-out values.
 *
 * @return None
 */
void matrix_refresh_bottom_out_ram(void);

/**
 * @brief Update the key matrix to reflect the current state of the keys
 *
 * @return true if a fresh ADC frame was processed, false otherwise
 */
bool matrix_scan(void);

/**
 * @brief Check whether any key currently has active travel (distance >= 10)
 *
 * @return true if any key has non-trivial travel
 */
bool matrix_has_active_travel(void);

/**
 * @brief Notify matrix scanner that PRF1 performance config changed
 *        (recomputes cached effective bottom-out and reciprocal span tables).
 */
void matrix_on_perf_config_changed(void);

/**
 * @brief Check whether a new completed ADC frame or mux group is ready for
 *        `matrix_scan()`
 *
 * @return true if fresh ADC data is ready to process
 */
bool matrix_has_new_frame(void);

/**
 * @brief Disable Rapid Trigger of a key
 *
 * This function is used by the advanced keys that override the Rapid Trigger
 * settings e.g. Dynamic Keystroke.
 *
 * @param key Key index
 * @param disable Whether to disable Rapid Trigger
 *
 * @return None
 */
void matrix_disable_rapid_trigger(uint8_t key, bool disable);
