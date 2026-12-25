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

#include "hid.h"

#include "commands.h"
#include "eeconfig.h"
#include "hardware/hardware.h"
#include "keycodes.h"
#include "matrix.h"
#if defined(MAD60HE_V2_RGB_ENABLED) && MAD60HE_V2_RGB_ENABLED
#include "rgb_engine.h"
#endif
#include "tusb.h"
#include "usb_descriptors.h"

// 4-byte aligned NKRO report union (7 x uint32_t = 28 B exact) so report diff
// and copy use aligned 32-bit word operations instead of unaligned ldr/str and
// newlib-nano's byte-by-byte Flash memcmp().
typedef union {
  hid_nkro_kb_report_t report;
  uint32_t words[7];
} __attribute__((aligned(4))) hid_kb_report_aligned_t;

_Static_assert(sizeof(hid_nkro_kb_report_t) == 28U,
               "hid_nkro_kb_report_t must be 28 bytes (7 x u32)");
_Static_assert(sizeof(hid_kb_report_aligned_t) == 28U,
               "hid_kb_report_aligned_t size mismatch");

// Track how many keys are currently in the 6KRO part of the report
static uint8_t num_6kro_keys;
static hid_kb_report_aligned_t kb_report_u;
#define kb_report (kb_report_u.report)
static uint8_t nkro_refcnt[NUM_NKRO_BYTES * 8];
static uint8_t mod_refcnt[8];
static uint8_t mouse_btn_refcnt[5];
static uint8_t host_kb_leds;

static uint16_t system_report;
static uint16_t consumer_report;
static hid_mouse_report_t mouse_report;

static uint16_t prev_system_report;
static uint16_t prev_consumer_report;
static hid_mouse_report_t prev_mouse_report;

#if !defined(HID_DISABLED)
static hid_kb_report_aligned_t prev_kb_report_u;
#define prev_kb_report (prev_kb_report_u.report)
static bool should_send_reports;
static bool wakeup_attempted;
static uint32_t last_wakeup_ms;
#if defined(__arm__) || defined(HMK_SIM_SOF_PHASE_LOCK)
static bool kb_defer_active;
static uint32_t kb_defer_start_ms;
#endif

__attribute__((always_inline)) static inline bool hid_kb_is_dirty(void) {
  uint32_t diff = 0U;
  for (uint32_t i = 0U; i < 7U; i++) {
    diff |= kb_report_u.words[i] ^ prev_kb_report_u.words[i];
  }
  return diff != 0U;
}

__attribute__((always_inline)) static inline void hid_kb_commit_prev(void) {
  for (uint32_t i = 0U; i < 7U; i++) {
    prev_kb_report_u.words[i] = kb_report_u.words[i];
  }
}

__attribute__((always_inline)) static inline bool hid_mouse_is_dirty(void) {
  return (prev_mouse_report.buttons != mouse_report.buttons) ||
         (prev_mouse_report.x != mouse_report.x) ||
         (prev_mouse_report.y != mouse_report.y) ||
         (prev_mouse_report.wheel != mouse_report.wheel) ||
         (prev_mouse_report.pan != mouse_report.pan);
}

__attribute__((always_inline)) static inline bool hid_aux_is_dirty(void) {
  return (system_report != prev_system_report) ||
         (consumer_report != prev_consumer_report) || hid_mouse_is_dirty();
}
#endif

/**
 * @brief Find the next available report and send it without blocking
 *
 * @param starting_report_id The report ID to start searching from
 *
 * @return true if no report needed sending or the report was queued, false if
 * the TinyUSB transfer failed to queue
 */
HMK_RAMFUNC static bool hid_send_hid_report(uint8_t starting_report_id) {
  for (uint8_t report_id = starting_report_id; report_id < REPORT_ID_COUNT;
       report_id++) {
    switch (report_id) {
    case REPORT_ID_SYSTEM_CONTROL:
      if (system_report == prev_system_report)
        // Don't send the report if it hasn't changed
        break;
      if (!tud_hid_n_report(USB_ITF_HID, report_id, &system_report,
                            sizeof(system_report)))
        return false;
      prev_system_report = system_report;
      return true;

    case REPORT_ID_CONSUMER_CONTROL:
      if (consumer_report == prev_consumer_report)
        // Don't send the report if it hasn't changed
        break;
      if (!tud_hid_n_report(USB_ITF_HID, report_id, &consumer_report,
                            sizeof(consumer_report)))
        return false;
      prev_consumer_report = consumer_report;
      return true;

    case REPORT_ID_MOUSE:
      if (!hid_mouse_is_dirty())
        // Don't send the report if it hasn't changed
        break;
      if (!tud_hid_n_report(USB_ITF_HID, report_id, &mouse_report,
                            sizeof(mouse_report)))
        return false;
      prev_mouse_report = mouse_report;
      return true;

    default:
      break;
    }
  }

  return true;
}

#if !defined(HID_DISABLED)
HMK_RAMFUNC static void hid_flush_reports(bool allow_wakeup) {
  const bool kb_dirty = hid_kb_is_dirty();
  const bool aux_dirty = hid_aux_is_dirty();

  if (!kb_dirty && !aux_dirty) {
#if defined(__arm__) || defined(HMK_SIM_SOF_PHASE_LOCK)
    kb_defer_active = false;
#endif
    should_send_reports = false;
    return;
  }

  if (!tud_mounted()) {
#if defined(__arm__) || defined(HMK_SIM_SOF_PHASE_LOCK)
    kb_defer_active = false;
#endif
    should_send_reports = true;
    return;
  }

  if (tud_suspended()) {
#if defined(__arm__) || defined(HMK_SIM_SOF_PHASE_LOCK)
    kb_defer_active = false;
#endif
    should_send_reports = true;
    // Wake up the host if suspended, rate-limiting retries so we never spin in
    // DWC2's remote-wakeup delay loop.
    if (allow_wakeup &&
        (!wakeup_attempted || timer_elapsed(last_wakeup_ms) >= 500U)) {
      wakeup_attempted = true;
      last_wakeup_ms = timer_read_fast();
      (void)board_usb_remote_wakeup();
    }
    return;
  }

  wakeup_attempted = false;

  bool still_pending = false;

  if (kb_dirty) {
    if (tud_hid_n_ready(USB_ITF_KEYBOARD)) {
#if defined(__arm__) || defined(HMK_SIM_SOF_PHASE_LOCK)
      bool defer_kb = false;
      if (eeconfig->options.high_polling_rate_enabled) {
        const bool timed_out =
            kb_defer_active && (timer_elapsed(kb_defer_start_ms) >= 2U);
        if (!timed_out && board_usb_kb_should_defer_commit(NULL)) {
          if (!kb_defer_active) {
            kb_defer_active = true;
            kb_defer_start_ms = timer_read_fast();
          }
          defer_kb = true;
        }
      }
      if (defer_kb) {
        still_pending = true;
      } else {
        kb_defer_active = false;
        if (tud_hid_n_report(USB_ITF_KEYBOARD, 0, &kb_report,
                             sizeof(kb_report))) {
          hid_kb_commit_prev();
#if defined(__arm__)
          board_usb_sof_record_commit();
#endif
        } else {
          still_pending = true;
        }
      }
#else
      if (tud_hid_n_report(USB_ITF_KEYBOARD, 0, &kb_report,
                           sizeof(kb_report))) {
        hid_kb_commit_prev();
      } else {
        still_pending = true;
      }
#endif
    } else {
      still_pending = true;
    }
  } else {
#if defined(__arm__) || defined(HMK_SIM_SOF_PHASE_LOCK)
    kb_defer_active = false;
#endif
  }

  if (aux_dirty) {
    if (tud_hid_n_ready(USB_ITF_HID)) {
      if (!hid_send_hid_report(REPORT_ID_SYSTEM_CONTROL) ||
          hid_aux_is_dirty()) {
        still_pending = true;
      }
    } else {
      still_pending = true;
    }
  }

  should_send_reports = still_pending;
}
#endif

void hid_init(void) {
  num_6kro_keys = 0U;
  memset(&kb_report, 0, sizeof(kb_report));
  memset(nkro_refcnt, 0, sizeof(nkro_refcnt));
  memset(mod_refcnt, 0, sizeof(mod_refcnt));
  memset(mouse_btn_refcnt, 0, sizeof(mouse_btn_refcnt));
  host_kb_leds = 0U;
#if !defined(HID_DISABLED) && (defined(__arm__) || defined(HMK_SIM_SOF_PHASE_LOCK))
  kb_defer_active = false;
  kb_defer_start_ms = 0U;
#endif
#if defined(MAD60HE_V2_RGB_ENABLED) && MAD60HE_V2_RGB_ENABLED
  rgb_notify_host_leds(host_kb_leds);
#endif
}

void hid_on_usb_reset(void) {
#if !defined(HID_DISABLED)
  memset(&prev_kb_report_u, 0, sizeof(prev_kb_report_u));
  prev_system_report = 0U;
  prev_consumer_report = 0U;
  memset(&prev_mouse_report, 0, sizeof(prev_mouse_report));
#if defined(__arm__) || defined(HMK_SIM_SOF_PHASE_LOCK)
  kb_defer_active = false;
  kb_defer_start_ms = 0U;
#endif
  if (hid_kb_is_dirty() || hid_aux_is_dirty()) {
    should_send_reports = true;
  }
#endif
}

uint8_t hid_get_kb_leds(void) { return host_kb_leds; }

HMK_RAMFUNC void hid_keycode_add(uint8_t keycode) {
  const uint16_t hid_code = keycode_to_hid[keycode];

  if (!hid_code)
    // No HID code for this keycode
    return;

  bool found = false;
  switch (keycode) {
  case KEYBOARD_KEYCODE_RANGE:
    if ((uint32_t)hid_code >= M_ARRAY_SIZE(nkro_refcnt))
      break;
    if (nkro_refcnt[hid_code] < UINT8_MAX)
      nkro_refcnt[hid_code]++;

    for (uint32_t i = 0; i < num_6kro_keys; i++) {
      if (kb_report.keycodes[i] == hid_code) {
        found = true;
        break;
      }
    }

    if (!found) {
      if (num_6kro_keys == 6) {
        // If the 6KRO report is full, remove the oldest key
        for (uint32_t i = 0; i < 5; i++)
          kb_report.keycodes[i] = kb_report.keycodes[i + 1];
        num_6kro_keys--;
      }
      kb_report.keycodes[num_6kro_keys++] = (uint8_t)hid_code;
    }
    kb_report.bitmap[hid_code / 8U] |= (uint8_t)(1U << (hid_code & 7U));
    break;

  case MODIFIER_KEYCODE_RANGE: {
    const uint32_t bit = (uint32_t)__builtin_ctz((unsigned int)hid_code);
    if (bit < M_ARRAY_SIZE(mod_refcnt) && mod_refcnt[bit] < UINT8_MAX)
      mod_refcnt[bit]++;
    kb_report.modifiers |= (uint8_t)hid_code;
    break;
  }

  case SYSTEM_KEYCODE_RANGE:
    system_report = hid_code;
    break;

  case CONSUMER_KEYCODE_RANGE:
    consumer_report = hid_code;
    break;

  case MOUSE_KEYCODE_RANGE:
    for (uint32_t bit = 0U; bit < M_ARRAY_SIZE(mouse_btn_refcnt); bit++) {
      if ((hid_code & (1U << bit)) != 0U) {
        if (mouse_btn_refcnt[bit] < UINT8_MAX)
          mouse_btn_refcnt[bit]++;
        mouse_report.buttons |= (uint8_t)(1U << bit);
      }
    }
    break;

  default:
    break;
  }
}

HMK_RAMFUNC void hid_keycode_remove(uint8_t keycode) {
  const uint16_t hid_code = keycode_to_hid[keycode];

  if (!hid_code)
    // No HID code for this keycode
    return;

  switch (keycode) {
  case KEYBOARD_KEYCODE_RANGE:
    if ((uint32_t)hid_code >= M_ARRAY_SIZE(nkro_refcnt))
      break;
    if (nkro_refcnt[hid_code] > 0U)
      nkro_refcnt[hid_code]--;
    if (nkro_refcnt[hid_code] > 0U)
      break;

    for (uint32_t i = 0U; i < num_6kro_keys; i++) {
      if (kb_report.keycodes[i] == hid_code) {
        for (uint32_t j = i; j + 1U < num_6kro_keys; j++) {
          kb_report.keycodes[j] = kb_report.keycodes[j + 1U];
        }
        num_6kro_keys--;
        kb_report.keycodes[num_6kro_keys] = 0U;
        break;
      }
    }
    kb_report.bitmap[hid_code / 8U] &= (uint8_t)~(1U << (hid_code & 7U));
    break;

  case MODIFIER_KEYCODE_RANGE: {
    const uint32_t bit = (uint32_t)__builtin_ctz((unsigned int)hid_code);
    if (bit < M_ARRAY_SIZE(mod_refcnt)) {
      if (mod_refcnt[bit] > 0U)
        mod_refcnt[bit]--;
      if (mod_refcnt[bit] > 0U)
        break;
    }
    kb_report.modifiers &= (uint8_t)~hid_code;
    break;
  }

  case SYSTEM_KEYCODE_RANGE:
    if (system_report == hid_code)
      // Only remove the system report if it matches the one we're trying to
      system_report = 0;
    break;

  case CONSUMER_KEYCODE_RANGE:
    if (consumer_report == hid_code)
      // Only remove the consumer report if it matches the one we're trying to
      consumer_report = 0;
    break;

  case MOUSE_KEYCODE_RANGE:
    for (uint32_t bit = 0U; bit < M_ARRAY_SIZE(mouse_btn_refcnt); bit++) {
      if ((hid_code & (1U << bit)) != 0U) {
        if (mouse_btn_refcnt[bit] > 0U)
          mouse_btn_refcnt[bit]--;
        if (mouse_btn_refcnt[bit] == 0U)
          mouse_report.buttons &= (uint8_t)~(1U << bit);
      }
    }
    break;

  default:
    break;
  }
}

HMK_RAMFUNC void hid_send_reports(void) {
#if !defined(HID_DISABLED)
  hid_flush_reports(true);
#endif
}

HMK_RAMFUNC void hid_task(void) {
#if !defined(HID_DISABLED)
  if (should_send_reports)
    hid_flush_reports(false);
#endif
}

HMK_RAMFUNC bool hid_has_pending_reports(void) {
#if !defined(HID_DISABLED)
  if (!should_send_reports || !tud_mounted() || tud_suspended())
    return false;
  if (hid_kb_is_dirty() && tud_hid_n_ready(USB_ITF_KEYBOARD))
    return true;
  if (hid_aux_is_dirty() && tud_hid_n_ready(USB_ITF_HID))
    return true;
  return false;
#else
  return false;
#endif
}

//--------------------------------------------------------------------+
// TinyUSB Callbacks
//--------------------------------------------------------------------+

uint16_t tud_hid_get_report_cb(uint8_t instance, uint8_t report_id,
                               hid_report_type_t report_type, uint8_t *buffer,
                               uint16_t reqlen) {
  return 0;
}

void tud_hid_set_report_cb(uint8_t instance, uint8_t report_id,
                           hid_report_type_t report_type, const uint8_t *buffer,
                           uint16_t bufsize) {
  if (instance == USB_ITF_RAW_HID && report_id == 0 &&
      report_type == HID_REPORT_TYPE_OUTPUT) {
    command_enqueue(buffer, bufsize);
  } else if (instance == USB_ITF_KEYBOARD && report_id == 0 &&
             report_type == HID_REPORT_TYPE_OUTPUT && bufsize >= 1U) {
    host_kb_leds = buffer[0];
#if defined(MAD60HE_V2_RGB_ENABLED) && MAD60HE_V2_RGB_ENABLED
    rgb_notify_host_leds(host_kb_leds);
#endif
  }
}

void tud_hid_report_complete_cb(uint8_t instance, const uint8_t *report,
                                uint16_t len) {
  if (instance == USB_ITF_HID && len > 0U) {
    // Start from the next report ID
    (void)hid_send_hid_report((uint8_t)(report[0] + 1U));
  }
}
