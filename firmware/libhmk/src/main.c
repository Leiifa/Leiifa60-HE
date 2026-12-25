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

#include "actuation_hd.h"
#include "advanced_keys.h"
#include "commands.h"
#include "crc32.h"
#include "deferred_actions.h"
#include "eeconfig.h"
#include "hardware/hardware.h"
#include "hid.h"
#include "layout.h"
#include "matrix.h"
#include "perf_config.h"
#include "rgb_engine.h"
#include "switch_types.h"
#include "tusb.h"
#include "wear_leveling.h"
#include "xinput.h"

HMK_RAMFUNC static __attribute__((noreturn, noinline)) void
main_loop(uint32_t boot_loop_start) {
  (void)boot_loop_start;

#if defined(MAD60HE_V2_SAFE_BOOT) &&                                           \
    defined(MAD60HE_BRINGUP_USB_ONLY) && MAD60HE_BRINGUP_USB_ONLY &&           \
    defined(MAD60HE_BRINGUP_AUTO_FALLBACK_MS)
  bool boot_ever_mounted = false;
#endif
#if defined(MAD60HE_V2_SAFE_BOOT) &&                                           \
    !(defined(MAD60HE_BRINGUP_USB_ONLY) && MAD60HE_BRINGUP_USB_ONLY)
  bool boot_healthy = false;
#endif
#if !(defined(MAD60HE_BRINGUP_USB_ONLY) && MAD60HE_BRINGUP_USB_ONLY)
  bool was_suspended = false;
  bool was_suspend_off = false;
#endif
#if defined(__arm__) && defined(MAD60HE_V2_SAFE_BOOT)
  // Stay wide awake (0 ns wake-up delay) for 10 ms after any USB event,
  // HID report, command, or active key travel before entering idle __WFI();
  // enter zero-shift 1 kHz deep-idle after 2,000 ms untouched.
  uint32_t last_active_ms = timer_read_fast();
#endif
#if defined(MAD60HE_V2_SAFE_BOOT)
  uint32_t last_wdt_ms = timer_read_fast();
#endif

  while (1) {
#if defined(MAD60HE_V2_SAFE_BOOT)
    {
      const uint32_t loop_ms = timer_read_fast();
      if (__builtin_expect(loop_ms != last_wdt_ms, 0)) {
        last_wdt_ms = loop_ms;
        board_watchdog_feed();
      }
    }
#if !(defined(MAD60HE_BRINGUP_USB_ONLY) && MAD60HE_BRINGUP_USB_ONLY)
    // In Stage 2+ daily-driver builds, USB mount confirms boot health once.
    if (__builtin_expect(!boot_healthy, 0)) {
      if (tud_mounted()) {
        board_mark_boot_healthy();
        boot_healthy = true;
      }
    }
#else
    if (tud_mounted()) {
#if defined(MAD60HE_BRINGUP_AUTO_FALLBACK_MS)
      boot_ever_mounted = true;
#endif
    }
#if defined(MAD60HE_BRINGUP_AUTO_FALLBACK_MS)
    else if (!boot_ever_mounted &&
             timer_elapsed(boot_loop_start) >=
                 MAD60HE_BRINGUP_AUTO_FALLBACK_MS) {
      board_enter_bootloader();
    }
#endif
#if defined(MAD60HE_BRINGUP_HID_CONFIRM_TIMEOUT_MS)
    // In Stage 1 Bring-Up, keep MAD60_CRASH_COOKIE armed and auto-reboot to
    // DuckBread IAP after 45 s unless Raw HID command processing confirms health.
    if (!board_is_boot_healthy() &&
        timer_elapsed(boot_loop_start) >=
            MAD60HE_BRINGUP_HID_CONFIRM_TIMEOUT_MS) {
      board_enter_bootloader();
    }
#endif
#endif
#endif

    if (tud_task_event_ready()) {
#if defined(__arm__) && defined(MAD60HE_V2_SAFE_BOOT)
      last_active_ms = timer_read_fast();
#if !(defined(MAD60HE_BRINGUP_USB_ONLY) && MAD60HE_BRINGUP_USB_ONLY)
      analog_set_deep_idle(false);
#endif
#endif
      tud_task();
    }
#if !(defined(MAD60HE_BRINGUP_USB_ONLY) && MAD60HE_BRINGUP_USB_ONLY)
    {
      const bool is_suspended = tud_suspended();
      if (__builtin_expect(is_suspended != was_suspended, 0)) {
        was_suspended = is_suspended;
        if (was_suspended) {
          const bool rw_en = board_usb_remote_wakeup_enabled();
          was_suspend_off = !rw_en;
          analog_set_deep_idle(false);
          actuation_hd_flush_pending_saves();
          perf_config_flush_pending_saves();
          wear_leveling_flush_pending();
          analog_set_suspended(true, rw_en);
        } else {
          analog_set_suspended(false, false);
          if (was_suspend_off) {
            was_suspend_off = false;
            matrix_request_wake_resync();
          }
#if defined(__arm__) && defined(MAD60HE_V2_SAFE_BOOT)
          last_active_ms = timer_read_fast();
#endif
        }
      }
    }
#endif
    hid_task();

    if (__builtin_expect(command_has_pending(), 0)) {
#if defined(__arm__) && defined(MAD60HE_V2_SAFE_BOOT)
      last_active_ms = timer_read_fast();
#if !(defined(MAD60HE_BRINGUP_USB_ONLY) && MAD60HE_BRINGUP_USB_ONLY)
      analog_set_deep_idle(false);
#endif
#endif
      command_task();
    }
#if !(defined(MAD60HE_BRINGUP_USB_ONLY) && MAD60HE_BRINGUP_USB_ONLY)
#if !defined(__arm__)
    analog_task();
#endif
#if defined(__arm__) && defined(MAD60HE_V2_SAFE_BOOT)
    if (__builtin_expect(analog_consume_deep_idle_wake_fast(), 0)) {
      last_active_ms = timer_read_fast();
    }
#endif
    if (matrix_scan()) {
      layout_task();
      if (__builtin_expect(xinput_is_active_fast(), 0)) {
        xinput_task();
      }
#if defined(__arm__) && defined(MAD60HE_V2_SAFE_BOOT)
      if (matrix_has_active_travel_fast() || hid_has_pending_reports()) {
        last_active_ms = timer_read_fast();
        analog_set_deep_idle(false);
      }
#endif
    }
    // Immediate USB turnaround after scan so incoming 8 kHz Raw HID commands
    // never wait behind rgb_task() or main-loop wraparound.
    if (tud_task_event_ready()) {
#if defined(__arm__) && defined(MAD60HE_V2_SAFE_BOOT)
      last_active_ms = timer_read_fast();
      analog_set_deep_idle(false);
#endif
      tud_task();
      hid_task();
      if (__builtin_expect(command_has_pending(), 0)) {
        command_task();
      }
    }
#if defined(MAD60HE_V2_RGB_ENABLED) && MAD60HE_V2_RGB_ENABLED
    if (!rgb_idle_skip()) {
      rgb_task();
    }
#endif
    if (__builtin_expect(perf_config_has_pending_save_fast(), 0)) {
      perf_config_flush_if_due();
    }
    if (__builtin_expect(actuation_hd_has_pending_save_fast(), 0)) {
      actuation_hd_flush_if_due();
    }
    if (__builtin_expect(wear_leveling_is_dirty_fast(), 0)) {
      wear_leveling_flush_if_due();
    }
#endif

#if defined(__arm__) && defined(MAD60HE_V2_SAFE_BOOT)
    const uint32_t idle_ms = timer_elapsed(last_active_ms);
#if !(defined(MAD60HE_BRINGUP_USB_ONLY) && MAD60HE_BRINGUP_USB_ONLY)
    if (!was_suspended && idle_ms >= 2000U &&
        !matrix_has_active_travel_fast() && !hid_has_pending_reports() &&
        !command_has_pending()) {
      analog_set_deep_idle(true);
    }
    const bool allow_idle_sleep = was_suspended || (idle_ms >= 10U);
#else
    const bool allow_idle_sleep = tud_suspended() || (idle_ms >= 10U);
#endif
    if (allow_idle_sleep) {
      __asm__ volatile("cpsid i" ::: "memory");
      const bool can_sleep =
          !tud_task_event_ready() &&
          !command_has_pending() &&
          !hid_has_pending_reports()
#if !(defined(MAD60HE_BRINGUP_USB_ONLY) && MAD60HE_BRINGUP_USB_ONLY)
          && !analog_has_ready_data_fast()
#if defined(MAD60HE_V2_RGB_ENABLED) && MAD60HE_V2_RGB_ENABLED
          && !rgb_needs_immediate_poll()
#endif
#endif
          ;
      if (can_sleep) {
        board_sleep_wfi();
      }
      __asm__ volatile("cpsie i" ::: "memory");
    }
#endif
  }
}

int main(void) {
  // Initialize the hardware
  board_init();
  timer_init();
  crc32_init();
  flash_init();
#if defined(MAD60HE_V2_SAFE_BOOT)
  board_watchdog_feed();
#endif

  // Initialize the persistent configuration
  wear_leveling_init();
  eeconfig_init();
  switch_types_init();
  perf_config_init();
  actuation_hd_init();
#if defined(MAD60HE_V2_SAFE_BOOT)
  board_watchdog_feed();
#endif

  // Initialize the core modules
#if !(defined(MAD60HE_BRINGUP_USB_ONLY) && MAD60HE_BRINGUP_USB_ONLY)
  analog_init();
#if defined(MAD60HE_V2_SAFE_BOOT)
  board_watchdog_feed();
#endif
#if defined(MAD60HE_V2_RGB_ENABLED) && MAD60HE_V2_RGB_ENABLED
  // Initialize RGB and flush the saved static base BEFORE matrix_init() so
  // the 5V/3.3V power rail settles under real LED load prior to rest-baseline
  // calibration!
  rgb_init();
  rgb_task();
  {
    const uint32_t rgb_settle_start = timer_read();
    while (timer_elapsed(rgb_settle_start) < 60U) {
      rgb_hw_poll_dma();
#if defined(MAD60HE_V2_SAFE_BOOT)
      board_watchdog_feed();
#endif
    }
  }
#endif
  matrix_init();
#if defined(MAD60HE_V2_SAFE_BOOT)
  board_watchdog_feed();
#endif
#endif
  hid_init();
  deferred_action_init();
  advanced_key_init();
  xinput_init();
  layout_init();
  command_init();

  tud_init(BOARD_TUD_RHPORT);

#if defined(MAD60HE_V2_SAFE_BOOT)
  board_watchdog_feed();
#endif

  main_loop(timer_read());
}
