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
  uint8_t reserved; // Firmware minor revision (14 = v2.14, 15 = v2.15)
  uint32_t frame_seq;
} analog_health_t;

// Backwards-compatible extended telemetry appended in free tail bytes 17..40 of 0xEE
#define FW_FEAT_ACT2_HD           (1UL << 0)
#define FW_FEAT_SOF_PHASE_LOCK    (1UL << 1)
#define FW_FEAT_PVM_2V9_GUARD     (1UL << 2)
#define FW_FEAT_TOURNAMENT_SAFE   (1UL << 3)
#define FW_FEAT_MUX_BLEED_SHIELD  (1UL << 4)
#define FW_FEAT_WL_DEBOUNCE       (1UL << 5)
#define FW_FEAT_WL_RAM_FALLBACK   (1UL << 6)
#define FW_FEAT_MAGNETIC_ANOMALY  (1UL << 7)
#define FW_FEAT_SOF_LOCKED_NOW    (1UL << 8)
#define FW_FEAT_TOURNAMENT_ACTIVE (1UL << 9)

typedef struct __attribute__((packed)) {
  uint16_t scan_to_usb_us;
  uint16_t sof_jitter_us_x10;
  uint16_t min_vdda_mv;
  uint32_t wl_erase_count;
  uint16_t pvm_brownout_count;
  uint32_t fw_feature_flags;
  uint16_t active_prio_muxes;
  uint16_t vdda_scale_q15;
  int16_t thermal_span_ppm;
  uint16_t reserved_ext;
} analog_health_ext_t;

_Static_assert(sizeof(analog_health_t) == 16U, "analog_health_t must be 16 B");
_Static_assert(sizeof(analog_health_ext_t) == 24U,
               "analog_health_ext_t must be 24 B");

/**
 * @brief Populate the latest analog health & die-temperature snapshot
 *
 * @param out Destination health struct
 *
 * @return None
 */
void analog_get_health(analog_health_t *out);

/**
 * @brief Populate extended 0xEE tail diagnostics (bytes 17..40).
 */
void analog_get_health_ext(analog_health_ext_t *out);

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

/**
 * @brief Enable/disable zero-baseline-shift adaptive deep-idle pacing (>2 s
 *        untouched -> 1 kHz SysTick-kicked full-speed sweeps, instant wake on
 *        >= 4 ADC counts change or any USB/HID/command activity).
 */
void analog_set_deep_idle(bool enable);

/**
 * @brief Kick one full 16 us-settled background sweep when parked in deep-idle
 *        (invoked from 1 kHz SysTick_Handler and on instant wake).
 */
void analog_deep_idle_kick(void);

//--------------------------------------------------------------------+
// Zero-Veneer SRAM Fast Accessors (ARM Cortex-M4)
//--------------------------------------------------------------------+

#if defined(__arm__) && (ADC_NUM_MUX_INPUTS > 0)
#define ANALOG_MUX_STATES_COUNT (1U << ADC_NUM_MUX_SELECT_PINS)
#define ANALOG_DMA_BUF_LEN                                                     \
  (((ADC_NUM_MUX_INPUTS + ADC_NUM_RAW_INPUTS) > 4U)                            \
       ? (ADC_NUM_MUX_INPUTS + ADC_NUM_RAW_INPUTS)                             \
       : 4U)

typedef struct __attribute__((aligned(4))) {
  uint32_t osq1;
  uint32_t osq2;
  uint32_t osq3;
  uint32_t scr_val;
  uint8_t count;
  uint8_t dtcnt;
  uint8_t mux_state;
  uint8_t key_idx[ANALOG_DMA_BUF_LEN];
  uint8_t _pad[32U - (19U + ANALOG_DMA_BUF_LEN)];
} analog_mux_plan_t;

_Static_assert(sizeof(analog_mux_plan_t) == 32U,
               "analog_mux_plan_t must be 32 bytes for power-of-2 indexing");

extern volatile uint16_t analog_live_values_sram[NUM_KEYS];
extern volatile uint8_t analog_mux_ready_mask_sram;
extern volatile uint8_t analog_prio_ready_mask_sram;
extern volatile uint8_t analog_active_prio_count_sram;
extern volatile uint8_t analog_deep_idle_woke_sram;
extern volatile uint16_t analog_vdda_scale_q15_sram;
extern volatile int16_t analog_thermal_dt_deci_c_sram;
extern volatile uint8_t analog_prev_mux_for_sram[ANALOG_MUX_STATES_COUNT];
extern uint8_t analog_key_mux_sram[NUM_KEYS];
extern uint8_t analog_key_ch_idx_sram[NUM_KEYS];
extern uint8_t analog_mux_ch_to_key_sram[ANALOG_MUX_STATES_COUNT]
                                         [ADC_NUM_MUX_INPUTS];
extern analog_mux_plan_t analog_mux_plans_sram[ANALOG_MUX_STATES_COUNT];
extern analog_mux_plan_t analog_prio_plans_sram[ANALOG_MUX_STATES_COUNT];

__attribute__((always_inline)) static inline uint16_t
analog_vdda_scale_q15_fast(void) {
  return analog_vdda_scale_q15_sram;
}

__attribute__((always_inline)) static inline int16_t
analog_thermal_dt_deci_c_fast(void) {
  return analog_thermal_dt_deci_c_sram;
}

__attribute__((always_inline)) static inline uint8_t
analog_key_ch_idx_fast(uint8_t key) {
  return (key < NUM_KEYS) ? analog_key_ch_idx_sram[key] : 0xFFU;
}

__attribute__((always_inline)) static inline uint8_t
analog_get_prev_key_for_fast(uint8_t key) {
  if (key >= NUM_KEYS)
    return 0xFFU;
  const uint8_t cur_m = analog_key_mux_sram[key];
  const uint8_t ch = analog_key_ch_idx_sram[key];
  if (cur_m >= ANALOG_MUX_STATES_COUNT || ch >= ADC_NUM_MUX_INPUTS)
    return 0xFFU;
  const uint8_t prev_m = analog_prev_mux_for_sram[cur_m];
  return analog_mux_ch_to_key_sram[prev_m][ch];
}

__attribute__((always_inline)) static inline bool
analog_consume_deep_idle_wake_fast(void) {
  if (__builtin_expect(analog_deep_idle_woke_sram == 0U, 1)) {
    return false;
  }
  analog_deep_idle_woke_sram = 0U;
  return true;
}

__attribute__((always_inline)) static inline uint8_t
analog_take_mask_lockfree(volatile uint8_t *ptr) {
  if (*ptr == 0U) {
    return 0U;
  }
  uint32_t val;
  uint32_t status;
  const uint32_t zero = 0U;
  do {
    __asm__ volatile("ldrexb %0, [%1]" : "=r"(val) : "r"(ptr) : "memory");
    __asm__ volatile("strexb %0, %1, [%2]"
                     : "=&r"(status)
                     : "r"(zero), "r"(ptr)
                     : "memory");
  } while (status != 0U);
  return (uint8_t)val;
}

__attribute__((always_inline)) static inline const volatile uint16_t *
analog_read_bank_ptr_fast(void) {
  return analog_live_values_sram;
}

__attribute__((always_inline)) static inline uint8_t
analog_take_ready_mux_mask_fast(void) {
  return analog_take_mask_lockfree(&analog_mux_ready_mask_sram);
}

__attribute__((always_inline)) static inline uint8_t
analog_take_ready_prio_mask_fast(void) {
  return analog_take_mask_lockfree(&analog_prio_ready_mask_sram);
}

__attribute__((always_inline)) static inline bool
analog_has_ready_data_fast(void) {
  return (analog_mux_ready_mask_sram != 0U) ||
         (analog_prio_ready_mask_sram != 0U);
}

__attribute__((always_inline)) static inline const uint8_t *
analog_mux_keys_fast(uint8_t mux_state, uint8_t *count_out) {
  *count_out = analog_mux_plans_sram[mux_state].count;
  return analog_mux_plans_sram[mux_state].key_idx;
}

__attribute__((always_inline)) static inline const uint8_t *
analog_prio_plan_keys_fast(uint8_t step, uint8_t *count_out) {
  if (step >= analog_active_prio_count_sram) {
    *count_out = 0U;
    return NULL;
  }
  *count_out = analog_prio_plans_sram[step].count;
  return analog_prio_plans_sram[step].key_idx;
}
#else
__attribute__((always_inline)) static inline const volatile uint16_t *
analog_read_bank_ptr_fast(void) {
  return analog_read_bank_ptr();
}

__attribute__((always_inline)) static inline uint8_t
analog_take_ready_mux_mask_fast(void) {
  return analog_take_ready_mux_mask();
}

__attribute__((always_inline)) static inline uint8_t
analog_take_ready_prio_mask_fast(void) {
  return analog_take_ready_prio_mask();
}

__attribute__((always_inline)) static inline bool
analog_has_ready_data_fast(void) {
  return analog_has_ready_data();
}

__attribute__((always_inline)) static inline const uint8_t *
analog_mux_keys_fast(uint8_t mux_state, uint8_t *count_out) {
  return analog_mux_keys(mux_state, count_out);
}

__attribute__((always_inline)) static inline const uint8_t *
analog_prio_plan_keys_fast(uint8_t step, uint8_t *count_out) {
  return analog_prio_plan_keys(step, count_out);
}

__attribute__((always_inline)) static inline uint16_t
analog_vdda_scale_q15_fast(void) {
  return 32768U;
}

__attribute__((always_inline)) static inline int16_t
analog_thermal_dt_deci_c_fast(void) {
  return 0;
}

extern uint8_t analog_get_prev_key_for(uint8_t key);
extern uint8_t analog_key_ch_idx(uint8_t key);

__attribute__((always_inline)) static inline uint8_t
analog_key_ch_idx_fast(uint8_t key) {
  return analog_key_ch_idx(key);
}

__attribute__((always_inline)) static inline uint8_t
analog_get_prev_key_for_fast(uint8_t key) {
  return analog_get_prev_key_for(key);
}
#endif
