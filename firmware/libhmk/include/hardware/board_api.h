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
#if defined(__arm__)
#include "at32f402_405.h"
#endif

//--------------------------------------------------------------------+
// Board-Specific API
//--------------------------------------------------------------------+

/**
 * @brief Initialize the board
 *
 * This function should initialize the clock, GPIO, and any other peripherals
 * needed by the board. It will be called at the beginning of the program.
 *
 * @return None
 */
void board_init(void);

/**
 * @brief Error handler
 *
 * This function should be called when an unrecoverable error occurs. It should
 * not return.
 *
 * @return None
 */
void board_error_handler(void);

/**
 * @brief Reset the board
 *
 * This function should not return.
 *
 * @return None
 */
void board_reset(void);

/**
 * @brief Enter the bootloader mode
 *
 * If bootloader mode is supported, this function should not return.
 *
 * @return None
 */
void board_enter_bootloader(void);

/**
 * @brief Get the board serial number
 *
 * The serial number is a UTF-8 string with a maximum length of 32 and no null
 * terminator.
 *
 * @param buf Buffer to store the serial number
 *
 * @return Length of the serial number in characters
 */
uint32_t board_serial(char *buf);

/**
 * @brief Get the current cycle count
 *
 * This function returns the current cycle count of the board's CPU. It can be
 * used for performance measurement or timing purposes.
 *
 * @return Current cycle count
 */
uint32_t board_cycle_count(void);

/**
 * @brief Re-open the USB PHY clock and issue USB remote wakeup when suspended
 *
 * @return true if remote wakeup signaling was issued
 */
bool board_usb_remote_wakeup(void);

/**
 * @brief Return whether USB host enabled remote wakeup prior to suspend
 *
 * @return true if remote wakeup is currently enabled by the host
 */
bool board_usb_remote_wakeup_enabled(void);

/**
 * @brief Enter shallow CPU sleep until the next interrupt (WFI, SLEEPDEEP=0)
 *
 * @return None
 */
#if defined(__arm__)
__attribute__((always_inline)) static inline void board_sleep_wfi(void) {
  __asm__ volatile("dsb\n\twfi" ::: "memory");
}
#else
void board_sleep_wfi(void);
#endif

/**
 * @brief Check whether USB HS 8 kHz JIT atomic commit should briefly hold a
 *        dirty keyboard report so remaining mux scans coalesce before host t_IN.
 *        Always returns false when USB HS SOF is not locked, suspended, or
 *        within the 25 us pre-IN commit window.
 */
bool board_usb_kb_should_defer_commit(uint32_t *ticks_until_in_out);

/**
 * @brief Query remaining 168 MHz ticks until the tracked host EP1 IN poll
 *        within the current 125 us USB HS microframe (0..20,999).
 *
 * @return true if USB HS SOF phase lock is active and valid
 */
bool board_usb_sof_ticks_until_in(uint32_t *ticks_out);

#if defined(__arm__)
void board_record_pvm_brownout(void);
uint16_t board_get_pvm_brownout_count(void);
void board_usb_sof_record_commit(void);
void board_usb_sof_get_stats(bool *locked_out, uint16_t *scan_to_usb_us_out,
                             uint16_t *jitter_us_x10_out);
#else
__attribute__((always_inline)) static inline void
board_record_pvm_brownout(void) {}
__attribute__((always_inline)) static inline uint16_t
board_get_pvm_brownout_count(void) {
  return 0U;
}
__attribute__((always_inline)) static inline void
board_usb_sof_record_commit(void) {}
__attribute__((always_inline)) static inline void
board_usb_sof_get_stats(bool *locked_out, uint16_t *scan_to_usb_us_out,
                        uint16_t *jitter_us_x10_out) {
  if (locked_out)
    *locked_out = false;
  if (scan_to_usb_us_out)
    *scan_to_usb_us_out = 0U;
  if (jitter_us_x10_out)
    *jitter_us_x10_out = 0U;
}
#endif

#if defined(MAD60HE_V2_SAFE_BOOT)
#if defined(__arm__)
__attribute__((always_inline)) static inline void board_watchdog_feed(void) {
  WDT->cmd = WDT_CMD_RELOAD;
}
#else
void board_watchdog_feed(void);
#endif
void board_mark_boot_healthy(void);
bool board_is_boot_healthy(void);
#endif
