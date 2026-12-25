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
// HID API
//--------------------------------------------------------------------+

/**
 * @brief Initialize the HID module
 *
 * @return None
 */
void hid_init(void);

/**
 * @brief Resync host HID state after USB mount/umount/reset so prev_kb_report
 *        never drifts out of parity with a freshly-reset host OS HID driver.
 */
void hid_on_usb_reset(void);

/**
 * @brief Add a keycode to the appropriate HID report
 *
 * @param keycode Keycode to add
 *
 * @return None
 */
void hid_keycode_add(uint8_t keycode);

/**
 * @brief Remove a keycode from the appropriate HID report
 *
 * @param keycode Keycode to remove
 *
 * @return None
 */
void hid_keycode_remove(uint8_t keycode);

/**
 * @brief Send any changed HID reports without blocking
 *
 * If an endpoint is busy or the host is suspended, pending reports remain
 * queued and are flushed by `hid_task()`.
 *
 * @return None
 */
void hid_send_reports(void);

/**
 * @brief Flush queued HID reports from the main loop after `tud_task()`
 *
 * @return None
 */
void hid_task(void);

/**
 * @brief Check whether any HID report is queued waiting to be transmitted
 *
 * @return true if a report is pending transmission
 */
bool hid_has_pending_reports(void);

/**
 * @brief Get the last HID keyboard LED bitmask reported by the host
 *
 * Bit 0: Num Lock, Bit 1: Caps Lock (0x02), Bit 2: Scroll Lock.
 *
 * @return Host keyboard LED bitmask
 */
uint8_t hid_get_kb_leds(void);

/**
 * @brief Re-open the USB PHY clock and issue USB remote wakeup when suspended
 *
 * Implemented by the board hardware layer.
 *
 * @return true if remote wakeup signaling was issued
 */
bool board_usb_remote_wakeup(void);
