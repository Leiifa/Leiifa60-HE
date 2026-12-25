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
// 0-WS SRAM Interpolated Micron Distance LUTs (All 6 Switch Curves)
//--------------------------------------------------------------------+

#define DISTANCE_LUT_SEGMENTS 256U
#define DISTANCE_LUT_ENTRIES  (DISTANCE_LUT_SEGMENTS + 1U) /* 257 */
#define DISTANCE_NUM_CURVES   6U

// Legacy alias kept for compatibility with external headers
#define DISTANCE_LUT_SIZE DISTANCE_LUT_ENTRIES

// 0-WS SRAM tables defined once in src/switch_types.c (3,084 B total):
//   0 = Type 3 / 9 (Magnetic Jade / Raptor HE V2 / Kailh, 3.40 mm)
//   1 = Type 4     (Magneto / Wanci Factory Default,      3.50 mm)
//   2 = Type 5     (Hejin Magnetic Amber,                 4.00 mm)
//   3 = Type 6     (Hejin Magnetic Amber Pro,             3.50 mm)
//   4 = Type 7     (TTC King of Magnetic Esports,         3.40 mm)
//   5 = Type 8     (Huano Omega Magnetic,                 3.50 mm)
extern uint16_t distance_luts_um_table[DISTANCE_NUM_CURVES][DISTANCE_LUT_ENTRIES];
extern uint16_t curve_max_um[DISTANCE_NUM_CURVES];
extern uint16_t curve_u8_scale_q16[DISTANCE_NUM_CURVES];
extern uint16_t curve_u8_to_um_q12[DISTANCE_NUM_CURVES];
extern uint16_t curve_um_to_4095_q15[DISTANCE_NUM_CURVES];

/**
 * @brief Convert Q4 ADC delta (ema_q4 - rest_q4) directly to physical microns
 *        (0..4000 um) with linear interpolation across 256 segments.
 *        Zero UDIV, zero float, max error <= 1.23 um across all 6 curves.
 */
__attribute__((always_inline)) static inline uint16_t
matrix_delta_q4_to_um(uint32_t delta_q4, uint16_t inv_q16,
                      const uint16_t *lut) {
  const uint32_t pos_q20 = delta_q4 * (uint32_t)inv_q16;
  const uint32_t idx = pos_q20 >> 20U;
  if (__builtin_expect(idx >= DISTANCE_LUT_SEGMENTS, 0)) {
    return lut[DISTANCE_LUT_SEGMENTS];
  }
  const uint32_t frac = (pos_q20 >> 12U) & 0xFFU;
  const uint32_t y0 = (uint32_t)lut[idx];
  const uint32_t dy = (uint32_t)lut[idx + 1U] - y0;
  return (uint16_t)(y0 + ((dy * frac + 128U) >> 8U));
}

/**
 * @brief Fast zero-UDIV projection from physical microns to legacy 0..255 byte.
 */
__attribute__((always_inline)) static inline uint8_t
matrix_um_to_u8(uint16_t dist_um, uint8_t curve_idx) {
  const uint32_t v =
      ((uint32_t)dist_um * (uint32_t)curve_u8_scale_q16[curve_idx] + 32768U) >>
      16U;
  return (v > 255U) ? 255U : (uint8_t)v;
}

/**
 * @brief Fast zero-UDIV conversion from legacy 0..255 byte to physical microns.
 */
__attribute__((always_inline)) static inline uint16_t
matrix_u8_to_um(uint8_t dist_u8, uint8_t curve_idx) {
  return (uint16_t)(((uint32_t)dist_u8 *
                         (uint32_t)curve_u8_to_um_q12[curve_idx] +
                     2048U) >>
                    12U);
}

/**
 * @brief Fast zero-UDIV conversion from physical microns to 12-bit (0..4095)
 *        for native 16-bit XInput analog steering.
 */
__attribute__((always_inline)) static inline uint16_t
matrix_um_to_4095(uint16_t dist_um, uint8_t curve_idx) {
  const uint32_t v =
      ((uint32_t)dist_um * (uint32_t)curve_um_to_4095_q15[curve_idx] +
       16384U) >>
      15U;
  return (v > 4095U) ? 4095U : (uint16_t)v;
}
