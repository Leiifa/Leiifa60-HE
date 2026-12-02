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
void rgb_hw_poll_dma(void);
bool rgb_hw_flush(const rgb_color_t frame[RGB_LED_COUNT]);

/* High-level Layered RGB Engine API */
void rgb_init(void);
void rgb_task(void);
void rgb_notify_key_press(uint8_t key);
bool rgb_reset_to_default(void);

void rgb_get_state(rgb_global_state_t *out);
bool rgb_set_state(const rgb_global_state_t *in);
bool rgb_get_layer(uint8_t idx, rgb_layer_t *out);
bool rgb_set_layer(uint8_t idx, const rgb_layer_t *in);
bool rgb_get_per_key(uint8_t offset, uint8_t count, rgb_color_t *out);
bool rgb_set_per_key(uint8_t offset, uint8_t count, const rgb_color_t *in);
bool rgb_apply_preset(uint8_t preset_id);
