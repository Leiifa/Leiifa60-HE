/*
 * Custom Layered AW20216S RGB Engine + Live Rapid Trigger Depth Glow +
 * Real Tachyon Mode for MADLIONS MAD60 HE V2 Ultra (AT32F405RCT7).
 */
#pragma once

#include "common.h"

#define RGB_LED_COUNT 61U
#define RGB_MAX_LAYERS 4U
#define RGB_PRESET_COUNT 8U
#define RGB_SOFT_BRIGHTNESS_CAP 178U /* ~70% of 255 for rail stability */

typedef struct __attribute__((packed)) {
  uint8_t r;
  uint8_t g;
  uint8_t b;
} rgb_color_t;

typedef enum {
  RGB_BASE_OFF = 0,
  RGB_BASE_SOLID = 1,
  RGB_BASE_GRADIENT = 2,
  RGB_BASE_PER_KEY = 3,
} rgb_base_mode_t;

typedef enum {
  RGB_FX_NONE = 0,
  RGB_FX_WAVE_RAINBOW = 1,
  RGB_FX_WAVE_DUAL = 2,
  RGB_FX_BREATHING = 3,
  RGB_FX_REACTIVE_FADE = 4,
  RGB_FX_REACTIVE_RIPPLE = 5,
  RGB_FX_RT_DEPTH = 6,
} rgb_fx_type_t;

typedef enum {
  RGB_BLEND_ALPHA = 0,
  RGB_BLEND_ADD = 1,
  RGB_BLEND_SCREEN = 2,
  RGB_BLEND_OVERRIDE = 3,
} rgb_blend_mode_t;

typedef enum {
  RGB_DIR_LEFT_TO_RIGHT = 0,
  RGB_DIR_RIGHT_TO_LEFT = 1,
  RGB_DIR_TOP_TO_BOTTOM = 2,
  RGB_DIR_BOTTOM_TO_TOP = 3,
  RGB_DIR_RADIAL = 4,
} rgb_dir_t;

typedef struct __attribute__((packed)) {
  uint8_t type;      /* rgb_fx_type_t */
  uint8_t blend;     /* rgb_blend_mode_t */
  uint8_t dir;       /* rgb_dir_t */
  uint8_t speed;     /* 0..255 */
  uint8_t width;     /* 1..255 */
  uint8_t opacity;   /* 0..255 */
  rgb_color_t color_a;
  rgb_color_t color_b;
} rgb_layer_t;

typedef struct __attribute__((packed)) {
  uint8_t brightness;        /* 0..255 (clamped to 178 unless unlocked) */
  uint8_t brightness_unlock; /* 0 = 70% cap, 1 = allow up to 100% */
  uint8_t tachyon_mode;      /* 1 = freeze dynamic RGB + pause RT glow */
  uint8_t preset_id;         /* last applied preset (0..7, 0xFF = custom) */
  uint8_t base_mode;         /* rgb_base_mode_t */
  uint8_t base_dir;          /* rgb_dir_t for RGB_BASE_GRADIENT */
  rgb_color_t base_color_a;
  rgb_color_t base_color_b;
} rgb_global_state_t;

#define RGB_IND_CAPS_EN         (1U << 0)
#define RGB_IND_FN_EN           (1U << 1)
#define RGB_IND_FN_SMART_GROUPS (1U << 2)
#define RGB_IND_FN_DIM_UNMAPPED (1U << 3)
#define RGB_IND_SHOW_IN_TACHYON (1U << 4)
#define RGB_IND_ACTIVE_PROFILE  (1U << 5)

typedef struct __attribute__((packed)) {
  uint8_t flags;                  /* bitmask of RGB_IND_* */
  uint8_t reserved;               /* must be 0 */
  rgb_color_t caps_color;         /* Caps Lock ON color */
  rgb_color_t fn_layer_color[3];  /* Fn Layer 1, 2, 3 fallback/single color */
  rgb_color_t group_nav_color;    /* Arrows & Navigation */
  rgb_color_t group_fkey_color;   /* F1..F24 */
  rgb_color_t group_media_color;  /* Consumer/Media/Vol/Brightness/System/Mouse */
  rgb_color_t group_sys_color;    /* Profiles, Layer Lock, Key Lock, MO */
} rgb_indicators_t; /* exact size: 26 bytes */

_Static_assert(sizeof(rgb_indicators_t) == 26U,
               "rgb_indicators_t must be 26 bytes");

/* Low-level hardware API implemented by src/hardware/at32f405xx/rgb_aw20216s.c */
typedef struct {
  uint8_t r_reg;
  uint8_t g_reg;
  uint8_t b_reg;
  uint8_t x;
  uint8_t y;
  uint8_t key_idx; /* 0..60 (exact 1:1 match with the 61 physical key switches) */
} rgb_led_hw_t;

extern const rgb_led_hw_t rgb_led_hw_map[RGB_LED_COUNT];

void rgb_hw_init(void);
bool rgb_hw_is_busy(void);
bool rgb_hw_dma_in_flight(void);
bool rgb_hw_is_waking(void);
void rgb_hw_poll_dma(void);
bool rgb_hw_flush(const rgb_color_t frame[RGB_LED_COUNT]);
bool rgb_hw_set_gccr(uint8_t gccr);
bool rgb_hw_set_chip_enable(bool enable);
bool rgb_hw_set_hw_power(bool enable);

/* High-level Layered RGB Engine API */
void rgb_init(void);
void rgb_task(void);
void rgb_flush_pending_saves(void);
bool rgb_needs_immediate_poll(void);
bool rgb_is_tachyon_active(void);
bool rgb_idle_skip(void);

#if defined(__arm__)
extern volatile uint8_t rgb_tachyon_active_fast;

__attribute__((always_inline)) static inline bool
rgb_is_tachyon_active_fast(void) {
  return rgb_tachyon_active_fast != 0U;
}
#else
__attribute__((always_inline)) static inline bool
rgb_is_tachyon_active_fast(void) {
  return rgb_is_tachyon_active();
}
#endif
void rgb_notify_key_press(uint8_t key);
bool rgb_reset_to_default(void);

void rgb_get_state(rgb_global_state_t *out);
bool rgb_set_state(const rgb_global_state_t *in);
bool rgb_get_layer(uint8_t idx, rgb_layer_t *out);
bool rgb_set_layer(uint8_t idx, const rgb_layer_t *in);
bool rgb_get_per_key(uint8_t offset, uint8_t count, rgb_color_t *out);
bool rgb_set_per_key(uint8_t offset, uint8_t count, const rgb_color_t *in);
bool rgb_apply_preset(uint8_t preset_id);

void rgb_get_indicators(rgb_indicators_t *out);
bool rgb_set_indicators(const rgb_indicators_t *in);
void rgb_notify_host_leds(uint8_t leds);
void rgb_notify_layer_change(void);
void rgb_notify_keymap_change(void);
