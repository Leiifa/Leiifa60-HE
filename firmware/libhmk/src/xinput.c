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

#include "xinput.h"

#include "device/usbd_pvt.h"
#include "distance.h"
#include "eeconfig.h"
#include "lib/usqrt.h"
#include "matrix.h"
#include "switch_types.h"
#include "tusb.h"
#include "usb_descriptors.h"

#define XINPUT_ANALOG_MAX 4095U
#define XINPUT_AXIS_HYST  32 /* ~0.1% deadband prevents xusb22.sys noise spam */

/**
 * @brief Convert square joystick coordinates [0..4095] to circular [0..4095]
 */
static uint16_t square_to_circular_hd(uint32_t x, uint32_t y) {
  const uint32_t max_sq = XINPUT_ANALOG_MAX * XINPUT_ANALOG_MAX;
  const uint32_t y_half_sq = (y * y) >> 1U;
  const uint32_t rad_sq = (max_sq > y_half_sq) ? (max_sq - y_half_sq) : 0U;
  const uint32_t root = usqrt32(rad_sq);
  const uint32_t res = (x * root) / XINPUT_ANALOG_MAX;
  return (res > XINPUT_ANALOG_MAX) ? (uint16_t)XINPUT_ANALOG_MAX : (uint16_t)res;
}

/**
 * @brief Apply the 4-point analog curve at full 12-bit [0..4095] resolution
 *        (16x smoother steering than legacy 8-bit 0..255!)
 */
static uint16_t apply_analog_curve_hd(uint16_t value,
                                      bool *is_key_end_deadzone) {
  const uint8_t (*curve)[2] = CURRENT_PROFILE.gamepad_options.analog_curve;
  const uint16_t x_end = (uint16_t)((uint32_t)curve[3][0] * 16U + (curve[3][0] >> 4U));
  const uint16_t x_start = (uint16_t)((uint32_t)curve[0][0] * 16U);

  *is_key_end_deadzone = (value > x_end);
  if (*is_key_end_deadzone)
    return (uint16_t)XINPUT_ANALOG_MAX;

  if (value <= x_start)
    return 0U;

  uint8_t i = 0;
  for (; i < 2; i++) {
    const uint16_t xi_next = (uint16_t)((uint32_t)curve[i + 1][0] * 16U);
    if (xi_next >= value)
      break;
  }

  const int32_t x1 = (int32_t)curve[i][0] * 16;
  const int32_t y1 = (int32_t)curve[i][1] * 16 + (int32_t)(curve[i][1] >> 4);
  const int32_t x2 = (int32_t)curve[i + 1][0] * 16 +
                     ((i == 2) ? (int32_t)(curve[3][0] >> 4) : 0);
  const int32_t y2 =
      (int32_t)curve[i + 1][1] * 16 + (int32_t)(curve[i + 1][1] >> 4);

  if (x2 <= x1)
    return (uint16_t)M_MIN((uint32_t)M_MAX(y2, 0), XINPUT_ANALOG_MAX);

  int32_t res = y1 + ((y2 - y1) * ((int32_t)value - x1)) / (x2 - x1);
  if (res < 0)
    res = 0;
  else if (res > (int32_t)XINPUT_ANALOG_MAX)
    res = (int32_t)XINPUT_ANALOG_MAX;
  return (uint16_t)res;
}

// Mapping for digital gamepad buttons to XInput button bitmasks
static const uint16_t keycode_to_bm[] = {
    [GP_BUTTON_A] = XINPUT_BUTTON_A,
    [GP_BUTTON_B] = XINPUT_BUTTON_B,
    [GP_BUTTON_X] = XINPUT_BUTTON_X,
    [GP_BUTTON_Y] = XINPUT_BUTTON_Y,
    [GP_BUTTON_UP] = XINPUT_BUTTON_UP,
    [GP_BUTTON_DOWN] = XINPUT_BUTTON_DOWN,
    [GP_BUTTON_LEFT] = XINPUT_BUTTON_LEFT,
    [GP_BUTTON_RIGHT] = XINPUT_BUTTON_RIGHT,
    [GP_BUTTON_START] = XINPUT_BUTTON_START,
    [GP_BUTTON_BACK] = XINPUT_BUTTON_BACK,
    [GP_BUTTON_HOME] = XINPUT_BUTTON_HOME,
    [GP_BUTTON_LS] = XINPUT_BUTTON_LS,
    [GP_BUTTON_RS] = XINPUT_BUTTON_RS,
    [GP_BUTTON_LB] = XINPUT_BUTTON_LB,
    [GP_BUTTON_RB] = XINPUT_BUTTON_RB,
};

static const uint8_t joystick_axes[][2] = {
    {GP_BUTTON_LS_LEFT, GP_BUTTON_LS_RIGHT}, // lx
    {GP_BUTTON_LS_DOWN, GP_BUTTON_LS_UP},    // ly
    {GP_BUTTON_RS_LEFT, GP_BUTTON_RS_RIGHT}, // rx
    {GP_BUTTON_RS_DOWN, GP_BUTTON_RS_UP},    // ry
};

static uint8_t endpoint_in;
static uint8_t endpoint_out;
volatile uint8_t xinput_active_fast;

static uint16_t pending_buttons;
static uint16_t analog_states[10]; /* 12-bit [0..4095] per analog input */
static bool analog_dirty;
static int8_t last_axis_dir[4];

#define ANALOG_STATE(button) analog_states[(button) - GP_BUTTON_LS_UP]

CFG_TUSB_MEM_SECTION CFG_TUSB_MEM_ALIGN static xinput_report_t tx_report = {
    .report_size = sizeof(xinput_report_t),
};
static xinput_report_t last_report = {.report_size = sizeof(xinput_report_t)};

static void xinput_reset_reports(void) {
  memset(&tx_report, 0, sizeof(tx_report));
  tx_report.report_size = sizeof(xinput_report_t);
  memset(&last_report, 0, sizeof(last_report));
  last_report.report_size = sizeof(xinput_report_t);
}

static bool xinput_report_meaningfully_changed(const xinput_report_t *next,
                                               const xinput_report_t *prev) {
  if (next->buttons != prev->buttons || next->lz != prev->lz ||
      next->rz != prev->rz) {
    return true;
  }
  for (uint32_t i = 0U; i < 4U; i++) {
    const int32_t a = (int32_t)next->joysticks[i];
    const int32_t b = (int32_t)prev->joysticks[i];
    if (a == b)
      continue;
    /* Always emit exact center (0) and full-scale extremes immediately */
    if (a == 0 || a == 32767 || a == -32767)
      return true;
    const int32_t d = (a > b) ? (a - b) : (b - a);
    if (d >= XINPUT_AXIS_HYST)
      return true;
  }
  return false;
}

void xinput_init(void) {
  xinput_active_fast = (endpoint_in != 0U) ? 1U : 0U;
  pending_buttons = 0;
  analog_dirty = false;
  memset(analog_states, 0, sizeof(analog_states));
  memset(last_axis_dir, 0, sizeof(last_axis_dir));
  xinput_reset_reports();
}

bool xinput_is_active(void) { return endpoint_in != 0; }

void xinput_process(uint8_t key) {
  if (key >= NUM_KEYS)
    return;

  const key_state_t *k = &key_matrix[key];
  const uint8_t keycode = CURRENT_PROFILE.gamepad_buttons[key];

  if (keycode == GP_BUTTON_NONE)
    return;

  switch (keycode) {
  case GP_BUTTON_A ... GP_BUTTON_RB: {
    if (k->is_pressed)
      pending_buttons |= keycode_to_bm[keycode];
    break;
  }
  case GP_BUTTON_LS_UP ... GP_BUTTON_RT: {
    const uint16_t val12 =
        matrix_um_to_4095(k->distance_um, switch_types_curve_idx(key));
    ANALOG_STATE(keycode) = M_MAX(ANALOG_STATE(keycode), val12);
    analog_dirty = true;
    break;
  }
  default: {
    break;
  }
  }
}

__attribute__((optimize("O2"))) void xinput_task(void) {
  if (!eeconfig->options.xinput_enabled || endpoint_in == 0) {
    if (pending_buttons != 0U) {
      pending_buttons = 0U;
    }
    if (analog_dirty) {
      analog_dirty = false;
      memset(analog_states, 0, sizeof(analog_states));
      memset(last_axis_dir, 0, sizeof(last_axis_dir));
    }
    return;
  }

  xinput_report_t next_report = {.report_size = sizeof(xinput_report_t)};
  next_report.buttons = pending_buttons;
  pending_buttons = 0;

  bool is_key_end_deadzone = false;
  next_report.lz = (uint8_t)(apply_analog_curve_hd(ANALOG_STATE(GP_BUTTON_LT),
                                                   &is_key_end_deadzone) >>
                             4U);
  next_report.rz = (uint8_t)(apply_analog_curve_hd(ANALOG_STATE(GP_BUTTON_RT),
                                                   &is_key_end_deadzone) >>
                             4U);

  uint16_t joystick_states[4] = {0};

  for (uint32_t i = 0; i < 4; i++) {
    const uint8_t neg_axis = joystick_axes[i][0];
    const uint8_t pos_axis = joystick_axes[i][1];

    if (CURRENT_PROFILE.gamepad_options.snappy_joystick)
      joystick_states[i] =
          M_MAX(ANALOG_STATE(neg_axis), ANALOG_STATE(pos_axis));
    else
      joystick_states[i] =
          (uint16_t)abs((int32_t)ANALOG_STATE(pos_axis) -
                        (int32_t)ANALOG_STATE(neg_axis));
  }

  for (uint32_t i = 0; i < 2; i++) {
    uint16_t *state = &joystick_states[i * 2];

    uint32_t x = state[0], y = state[1];
    const uint32_t magnitude = usqrt32(x * x + y * y);
    if (magnitude == 0U)
      continue;

    const uint32_t max_x =
        (x > y) ? XINPUT_ANALOG_MAX : (x * XINPUT_ANALOG_MAX) / y;
    const uint32_t max_y =
        (y > x) ? XINPUT_ANALOG_MAX : (y * XINPUT_ANALOG_MAX) / x;
    const uint32_t max_magnitude = usqrt32(max_x * max_x + max_y * max_y);
    const uint32_t norm_mag =
        (max_magnitude > 0U)
            ? M_MIN((magnitude * XINPUT_ANALOG_MAX) / max_magnitude,
                    XINPUT_ANALOG_MAX)
            : XINPUT_ANALOG_MAX;
    const uint32_t new_magnitude =
        apply_analog_curve_hd((uint16_t)norm_mag, &is_key_end_deadzone);

    if (is_key_end_deadzone) {
      x = (x == 0U) ? 0U : XINPUT_ANALOG_MAX;
      y = (y == 0U) ? 0U : XINPUT_ANALOG_MAX;
    } else {
      x = (max_x * new_magnitude) / XINPUT_ANALOG_MAX;
      y = (max_y * new_magnitude) / XINPUT_ANALOG_MAX;
    }

    if (!CURRENT_PROFILE.gamepad_options.square_joystick) {
      state[0] = square_to_circular_hd(x, y);
      state[1] = square_to_circular_hd(y, x);
    } else {
      state[0] = (uint16_t)x;
      state[1] = (uint16_t)y;
    }
  }

  for (uint32_t i = 0; i < 4; i++) {
    const uint8_t neg_axis = joystick_axes[i][0];
    const uint8_t pos_axis = joystick_axes[i][1];
    const uint16_t neg_val = ANALOG_STATE(neg_axis);
    const uint16_t pos_val = ANALOG_STATE(pos_axis);

    if (pos_val > neg_val) {
      last_axis_dir[i] = 1;
    } else if (neg_val > pos_val) {
      last_axis_dir[i] = -1;
    } else if (pos_val == 0U) {
      last_axis_dir[i] = 0;
    }

    const int32_t scaled =
        (int32_t)(((uint32_t)joystick_states[i] * 32767U + 2047U) /
                  XINPUT_ANALOG_MAX);
    if (joystick_states[i] == 0U) {
      next_report.joysticks[i] = 0;
    } else if (last_axis_dir[i] >= 0) {
      next_report.joysticks[i] = (int16_t)scaled;
    } else {
      next_report.joysticks[i] = (int16_t)(-scaled);
    }
  }

  if (tud_ready() && endpoint_in != 0 &&
      !usbd_edpt_busy(BOARD_TUD_RHPORT, endpoint_in) &&
      xinput_report_meaningfully_changed(&next_report, &last_report)) {
    if (usbd_edpt_claim(BOARD_TUD_RHPORT, endpoint_in)) {
      tx_report = next_report;
      if (usbd_edpt_xfer(BOARD_TUD_RHPORT, endpoint_in, (uint8_t *)&tx_report,
                         sizeof(xinput_report_t))) {
        last_report = next_report;
      } else {
        (void)usbd_edpt_release(BOARD_TUD_RHPORT, endpoint_in);
      }
    }
  }

  if (analog_dirty) {
    analog_dirty = false;
    memset(analog_states, 0, sizeof(analog_states));
  }
}

//---------------------------------------------------------------------+
// TinyUSB Callbacks
//---------------------------------------------------------------------+

static void xinput_driver_init(void) {}

static void xinput_driver_reset(uint8_t rhport) {
  (void)rhport;
  endpoint_in = 0;
  endpoint_out = 0;
  xinput_active_fast = 0U;
  pending_buttons = 0;
  analog_dirty = false;
  memset(analog_states, 0, sizeof(analog_states));
  memset(last_axis_dir, 0, sizeof(last_axis_dir));
  xinput_reset_reports();
}

static uint16_t xinput_driver_open(uint8_t rhport,
                                   const tusb_desc_interface_t *desc_intf,
                                   uint16_t max_len) {
  (void)max_len;
  if (desc_intf->bInterfaceClass == TUSB_CLASS_VENDOR_SPECIFIC &&
      desc_intf->bInterfaceSubClass == XINPUT_SUBCLASS_DEFAULT &&
      desc_intf->bInterfaceProtocol == XINPUT_PROTOCOL_DEFAULT) {
    TU_ASSERT(usbd_open_edpt_pair(rhport, tu_desc_next(tu_desc_next(desc_intf)),
                                  desc_intf->bNumEndpoints, TUSB_XFER_INTERRUPT,
                                  &endpoint_out, &endpoint_in),
              0);
    xinput_active_fast = (endpoint_in != 0U) ? 1U : 0U;

    return XINPUT_DESC_LEN;
  }

  return 0;
}

static bool
xinput_driver_control_xfer_cb(uint8_t rhport, uint8_t stage,
                              tusb_control_request_t const *request) {
  (void)rhport;
  (void)stage;
  (void)request;
  return true;
}

static bool xinput_driver_xfer_cb(uint8_t rhport, uint8_t ep_addr,
                                  xfer_result_t result,
                                  uint32_t xferred_bytes) {
  (void)rhport;
  (void)ep_addr;
  (void)result;
  (void)xferred_bytes;
  return true;
}

static const usbd_class_driver_t xinput_driver = {
    .init = xinput_driver_init,
    .reset = xinput_driver_reset,
    .open = xinput_driver_open,
    .control_xfer_cb = xinput_driver_control_xfer_cb,
    .xfer_cb = xinput_driver_xfer_cb,
    .sof = NULL,
};

const usbd_class_driver_t *usbd_app_driver_get_cb(uint8_t *driver_count) {
  *driver_count = 1;

  return &xinput_driver;
}
