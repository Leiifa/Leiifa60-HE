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
// Analog Configuration
//--------------------------------------------------------------------+

// Maximum ADC value
#define ADC_MAX_VALUE ((1 << ADC_RESOLUTION) - 1)

#if !defined(ADC_NUM_MUX_INPUTS)
// Number of ADC inputs that are connected to the multiplexer
#define ADC_NUM_MUX_INPUTS 0
#endif

#if ADC_NUM_MUX_INPUTS > 0
#if !defined(ADC_MUX_INPUT_CHANNELS)
#error "ADC_MUX_INPUT_CHANNELS is not defined"
#endif

#if !defined(ADC_NUM_MUX_SELECT_PINS)
#error "ADC_NUM_MUX_SELECT_PINS is not defined"
#endif

#if !defined(ADC_MUX_SELECT_PORTS)
#error "ADC_MUX_SELECT_PORTS is not defined"
#endif

#if !defined(ADC_MUX_SELECT_PINS)
#error "ADC_MUX_SELECT_PINS is not defined"
#endif

#if !defined(ADC_MUX_INPUT_MATRIX)
#error "ADC_MUX_INPUT_MATRIX is not defined"
#endif

#if !defined(ADC_SAMPLE_DELAY)
// Delay in microseconds to allow the multiplexer outputs to settle
#define ADC_SAMPLE_DELAY 20
#endif

_Static_assert((F_CPU / 1000000) * ADC_SAMPLE_DELAY < 65536,
               "ADC_SAMPLE_DELAY exceeds maximum timer period");
#endif

#if !defined(ADC_NUM_RAW_INPUTS)
// Number of ADC inputs that are connected directly to the keys
#define ADC_NUM_RAW_INPUTS 0
#endif

#if ADC_NUM_RAW_INPUTS > 0
#if !defined(ADC_RAW_INPUT_CHANNELS)
#error "ADC_RAW_INPUT_CHANNELS is not defined"
#endif

#if !defined(ADC_RAW_INPUT_VECTOR)
#error "ADC_RAW_INPUT_VECTOR is not defined"
#endif
#endif

#if !(0 < (ADC_NUM_MUX_INPUTS + ADC_NUM_RAW_INPUTS) &&                         \
      (ADC_NUM_MUX_INPUTS + ADC_NUM_RAW_INPUTS) <= ADC_NUM_CHANNELS)
#error "Invalid number of ADC inputs"
#endif

//--------------------------------------------------------------------+
// Analog API
//--------------------------------------------------------------------+

/**
 * @brief Initialize the analog module
 *
 * This function should initialize the ADC peripheral and any other peripherals
 * needed to scan the keys. In a non-blocking implementation, this function
 * can be used to start the ADC conversion loop.
 *
 * @return None
 */
void analog_init(void);

/**
 * @brief Analog task
 *
 * This function will be called before reading the ADC values. In a blocking
 * implementation, this function can be used to start and wait for the ADC
 * conversion to complete.
 *
 * @return None
 */
void analog_task(void);

/**
 * @brief Read the raw ADC value of the specified key
 *
 * @param key Key index
 *
 * @return Raw ADC value
 */
uint16_t analog_read(uint8_t key);

/**
 * @brief Return a pointer to the currently published tear-free ADC bank
 *
 * Snapshotting this pointer once per scan guarantees single-frame coherence
 * across all keys and avoids per-key cross-TU calls in the hot loop.
 *
 * @return Pointer to `NUM_KEYS` raw ADC readings for the active read bank
 */
const volatile uint16_t *analog_read_bank_ptr(void);

/**
 * @brief Atomically take and clear the bitmask of background mux states whose
 *        latest DMA transfer has completed and is ready for immediate scan.
 */
uint8_t analog_take_ready_mux_mask(void);

/**
 * @brief Non-destructively peek whether any background mux state or priority
 *        plan has completed data waiting for `matrix_scan()`.
 */
bool analog_has_ready_data(void);

/**
 * @brief Atomically take and clear the bitmask of priority mux plan steps
 *        whose latest DMA transfer has completed and is ready for scan.
 */
uint8_t analog_take_ready_prio_mask(void);

/**
 * @brief Return pointer to valid key indices belonging to `mux_state`.
 */
const uint8_t *analog_mux_keys(uint8_t mux_state, uint8_t *count_out);

/**
 * @brief Return pointer to valid key indices belonging to priority plan `step`.
 */
const uint8_t *analog_prio_plan_keys(uint8_t step, uint8_t *count_out);

/**
 * @brief Rebuild Hyper-Tachyon priority-key interleaved scan plan safely with
 *        DMA IRQ masked (called whenever Tachyon or PRF1 changes).
 */
void analog_refresh_scan_plan(void);

/**
 * @brief Return the monotonic count of completed full-board ADC scan frames
 *
 * Increments once each time all multiplexer channels (or raw inputs) have been
 * sampled. Used by `matrix_recalibrate()` and health telemetry.
 *
 * @return Completed full-board ADC frame count
 */
uint32_t analog_frame_count(void);

/**
 * @brief Board analog health and die-temperature telemetry snapshot
 */
typedef struct __attribute__((packed)) {
  uint16_t vdda_mv;
  uint16_t pb0_adc;
  uint16_t pa4_adc;
  int16_t temp_deci_c;
  uint16_t sysclk_mhz;
  uint8_t brownout_active;
  uint8_t reserved; // Firmware minor revision (0 = v2.11, 12 = v2.12, 13 = v2.13, 14 = v2.14)
  uint32_t frame_seq;
} analog_health_t;

/**
 * @brief Populate the latest analog health & die-temperature snapshot
 *
 * @param out Destination health struct
 *
 * @return None
 */
void analog_get_health(analog_health_t *out);

/**
 * @brief Return whether hysteresis-debounced rail brownout is currently active
 *
 * @return true if brownout condition is latched active
 */
bool analog_is_brownout(void);

/**
 * @brief Transition ADC/TMR3 scanning between active, low-rate wake, and off
 *
 * @param suspended True when USB is suspended, false when active
 * @param low_rate_wake When suspended, true to run 500 Hz (2 ms) wake scan,
 *                      false to fully stop ADC1/TMR3/DMA
 *
 * @return None
 */
void analog_set_suspended(bool suspended, bool low_rate_wake);
