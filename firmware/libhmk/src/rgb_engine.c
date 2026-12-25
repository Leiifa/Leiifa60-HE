/*
 * Custom Layered RGB Engine (Base Layer + 4 Stackable Effect Layers +
 * Live Rapid Trigger Depth Glow + Real Tachyon Mode) for MAD60 HE V2 Ultra.
 *
 * Pure integer math (< 80 us/frame @ 216 MHz), 60 FPS pacing, zero SPI traffic
 * when static or in Tachyon Mode, and exact lossless per-key RGB storage.
 */
#include "rgb_engine.h"

#if defined(MAD60HE_V2_RGB_ENABLED) && MAD60HE_V2_RGB_ENABLED

#include "crc32.h"
#include "eeconfig.h"
#include "hardware/hardware.h"
#include "hid.h"
#include "keycodes.h"
#include "layout.h"
#include "lib/bitmap.h"
#include "lib/usqrt.h"
#include "matrix.h"
#include "tusb.h"
#include "wear_leveling.h"

#define RGB_FRAME_INTERVAL_MS   16U   /* ~62.5 FPS */
#define RGB_MAX_RIPPLES         4U
#define RGB_BROWNOUT_STEP       24U
#define RGB_BROWNOUT_MIN_BRIGHT 16U
#define RGB_BROWNOUT_STEP_MS    500U
#define RGB_BROWNOUT_RECOVER_MS 2000U
#define RGB_GCCR_MIN            0x40U /* 64 */
#define RGB_GCCR_MAX            0xC8U /* 200 */
#define RGB_PERSIST_MAGIC_V1    0x52474231UL /* Legacy "RGB1" */
#define RGB_PERSIST_MAGIC_V2    0x52474232UL /* Aligned "RGB2" (crc32 at offset 4) */
#define RGB_IND_PERSIST_MAGIC   0x494E4431UL /* Aligned "IND1" (crc32 at offset 4) */
#define RGB_SAVE_DEBOUNCE_MS    1500U
#define RGB_WL_ADDR            (WL_VIRTUAL_SIZE - 512U)
#define RGB_IND_WL_ADDR        (RGB_WL_ADDR + 256U)
#define RGB_IND_VALID_FLAGS_MASK                                               \
  (RGB_IND_CAPS_EN | RGB_IND_FN_EN | RGB_IND_FN_SMART_GROUPS |                 \
   RGB_IND_FN_DIM_UNMAPPED | RGB_IND_SHOW_IN_TACHYON | RGB_IND_ACTIVE_PROFILE)

/* Legacy v2.04 packed persistence record ("RGB1", crc32 at end = offset 247) */
typedef struct __attribute__((packed)) {
  uint32_t magic;
  rgb_global_state_t state;
  rgb_layer_t layers[RGB_MAX_LAYERS];
  rgb_color_t per_key[RGB_LED_COUNT];
  uint32_t crc32;
} rgb_persist_v1_t;

/* v2.05 aligned persistence record ("RGB2"): crc32 at offset 4 right after
 * magic lets wear_leveling_write()'s prefix/suffix trimmer write only the
 * changed slice (~8-16 B on state/brightness edits vs 247 B -> 20-42x less
 * flash wear!). */
typedef struct __attribute__((packed, aligned(4))) {
  uint32_t magic;
  uint32_t crc32;
  rgb_global_state_t state;
  rgb_layer_t layers[RGB_MAX_LAYERS];
  rgb_color_t per_key[RGB_LED_COUNT];
  uint8_t reserved;
} rgb_persist_t;

#define RGB_PERSIST_V2_CRC_LEN                                                 \
  (sizeof(rgb_global_state_t) + sizeof(rgb_layer_t) * RGB_MAX_LAYERS +         \
   sizeof(rgb_color_t) * RGB_LED_COUNT)

_Static_assert(RGB_LED_COUNT == NUM_KEYS,
               "RGB engine assumes 1:1 LED to key index mapping");
_Static_assert(sizeof(eeconfig_t) <= RGB_WL_ADDR,
               "RGB persistent block overlaps eeconfig_t");
_Static_assert(RGB_WL_ADDR + sizeof(rgb_persist_t) <= WL_VIRTUAL_SIZE,
               "RGB persistent block exceeds WL_VIRTUAL_SIZE");
_Static_assert(sizeof(rgb_persist_t) == 252U,
               "rgb_persist_t must be 4-byte aligned 252 bytes");
_Static_assert(offsetof(rgb_persist_t, crc32) == 4U,
               "rgb_persist_t crc32 must be at offset 4");
_Static_assert(offsetof(rgb_persist_t, state) == 8U,
               "rgb_persist_t state must be 4-byte aligned at offset 8");
/* v2.09 aligned indicator persistence record ("IND1"): separate from "RGB2"
 * for 100% backwards compatibility with existing user RGB configs. */
typedef struct __attribute__((packed, aligned(4))) {
  uint32_t magic;
  uint32_t crc32;
  rgb_indicators_t indicators;
  uint8_t pad[2];
} rgb_ind_persist_t;

_Static_assert(sizeof(rgb_persist_v1_t) == 251U,
               "Legacy RGB1 record size mismatch");
_Static_assert(offsetof(rgb_persist_v1_t, crc32) == 247U,
               "Legacy RGB1 crc32 offset mismatch");
_Static_assert(sizeof(rgb_ind_persist_t) == 36U,
               "rgb_ind_persist_t must be 4-byte aligned 36 bytes");
_Static_assert(offsetof(rgb_ind_persist_t, crc32) == 4U,
               "rgb_ind_persist_t crc32 must be at offset 4");
_Static_assert(offsetof(rgb_ind_persist_t, indicators) == 8U,
               "rgb_ind_persist_t indicators must be 4-byte aligned at offset 8");
_Static_assert(RGB_WL_ADDR + sizeof(rgb_persist_t) <= RGB_IND_WL_ADDR,
               "RGB indicators persistent block overlaps rgb_persist_t");
_Static_assert(RGB_IND_WL_ADDR + sizeof(rgb_ind_persist_t) <= WL_VIRTUAL_SIZE,
               "RGB indicators persistent block exceeds WL_VIRTUAL_SIZE");

/* Precomputed X/Y normalized coordinates 0..255 matching rgb_led_hw_map[0..60],
 * eliminating per-LED UDIVs in led_dir_coord() every frame. */
static const uint8_t x_coord[RGB_LED_COUNT] = {
      0U,  19U,  38U,  59U,  78U,  97U, 117U, 137U, 157U, 176U, 195U, 216U,
    235U, 255U,   0U,  19U,  38U,  59U,  78U,  97U, 117U, 137U, 157U, 176U,
    195U, 216U, 235U, 255U,   0U,  19U,  38U,  59U,  78U,  97U, 117U, 137U,
    157U, 176U, 195U, 216U, 255U,  19U,  59U,  78U,  97U, 117U, 137U, 157U,
    176U, 195U, 216U, 235U, 255U,   0U,  19U,  38U, 117U, 176U, 195U, 216U,
    235U,
};

static const uint8_t y_coord[RGB_LED_COUNT] = {
      0U,   0U,   0U,   0U,   0U,   0U,   0U,   0U,   0U,   0U,   0U,   0U,
      0U,   0U,  63U,  63U,  63U,  63U,  63U,  63U,  63U,  63U,  63U,  63U,
     63U,  63U,  63U,  63U, 127U, 127U, 127U, 127U, 127U, 127U, 127U, 127U,
    127U, 127U, 127U, 127U, 127U, 191U, 191U, 191U, 191U, 191U, 191U, 191U,
    191U, 191U, 191U, 191U, 191U, 255U, 255U, 255U, 255U, 255U, 255U, 255U,
    255U,
};

/* Precomputed radial coordinate 0..255 from board center (112, 32) matching
 * rgb_led_hw_map[0..60], eliminating 61 sqrt computations per frame. */
static const uint8_t radial_coord[RGB_LED_COUNT] = {
    251U, 223U, 196U, 170U, 151U, 135U, 125U, 125U, 135U, 151U, 170U, 196U,
    223U, 251U, 227U, 196U, 164U, 133U, 103U,  80U,  64U,  64U,  80U, 103U,
    133U, 164U, 196U, 227U, 219U, 186U, 153U, 117U,  84U,  51U,  17U,  17U,
     51U,  84U, 117U, 153U, 219U, 196U, 133U, 103U,  80U,  64U,  64U,  80U,
    103U, 133U, 164U, 196U, 227U, 251U, 223U, 196U, 125U, 151U, 170U, 196U,
    223U,
};

typedef struct {
  uint8_t x;
  uint8_t y;
  uint32_t start_ms;
  bool active;
} rgb_ripple_t;

static rgb_global_state_t rgb_state;
static rgb_layer_t rgb_layers[RGB_MAX_LAYERS];
static rgb_color_t per_key_colors[RGB_LED_COUNT];
static rgb_indicators_t rgb_indicators;
static rgb_color_t frame_buf[RGB_LED_COUNT];
static rgb_color_t prev_frame_buf[RGB_LED_COUNT];

/* Fast SRAM caches for zero-veneer hot paths (matrix_scan / layout_task / main) */
volatile uint8_t rgb_tachyon_active_fast = 0U;
static uint8_t rgb_layer_caps_mask = 0U;
#define RGB_CAP_CONTINUOUS (1U << 0)
#define RGB_CAP_RT_DEPTH   (1U << 1)
#define RGB_CAP_FADE       (1U << 2)
#define RGB_CAP_RIPPLE     (1U << 3)

/* Chunked non-blocking frame render state: caps rgb_task() worst-case latency
 * below ~14 us per main-loop iteration (16 LEDs/slice x 4 slices = 61 LEDs). */
#define RGB_RENDER_CHUNK_LEDS 16U
typedef struct {
  bool active;
  uint8_t cursor;
  uint8_t pwm_brightness;
  uint32_t now_ms;
  uint32_t speed_step[RGB_MAX_LAYERS];
  uint32_t width[RGB_MAX_LAYERS];
  rgb_color_t breath_src[RGB_MAX_LAYERS];
  uint8_t breath_alpha[RGB_MAX_LAYERS];
  uint32_t ripple_radius[RGB_MAX_LAYERS][RGB_MAX_RIPPLES];
  uint32_t ripple_band[RGB_MAX_LAYERS];
  bool layer_active[RGB_MAX_LAYERS];
  bool do_rt;
  bool do_fade;
  bool do_ripple;
  bool fn_overlay_active;
  uint8_t active_layer;
  rgb_color_t fn_layer_color;
  uint8_t fn_trigger_kc;
  bool fn_smart_groups;
  bool fn_dim_unmapped;
  bool fn_active_pf_hl;
  uint8_t cur_profile;
  bool caps_overlay_active;
  bool caps_fallback_key28;
} rgb_render_ctx_t;

static rgb_render_ctx_t rgb_render_ctx;

static void rgb_sync_fast_caps(void) {
  rgb_tachyon_active_fast = (rgb_state.tachyon_mode != 0U) ? 1U : 0U;
  uint8_t caps = 0U;
  if (rgb_state.tachyon_mode == 0U) {
    for (uint32_t i = 0U; i < RGB_MAX_LAYERS; i++) {
      if (rgb_layers[i].opacity == 0U)
        continue;
      switch (rgb_layers[i].type) {
      case RGB_FX_WAVE_RAINBOW:
      case RGB_FX_WAVE_DUAL:
      case RGB_FX_BREATHING:
        caps |= RGB_CAP_CONTINUOUS;
        break;
      case RGB_FX_RT_DEPTH:
        caps |= RGB_CAP_RT_DEPTH;
        break;
      case RGB_FX_REACTIVE_FADE:
        caps |= RGB_CAP_FADE;
        break;
      case RGB_FX_REACTIVE_RIPPLE:
        caps |= RGB_CAP_RIPPLE;
        break;
      default:
        break;
      }
    }
  }
  rgb_layer_caps_mask = caps;
}

/* Event-driven indicator tracking (zero polling in Tachyon Mode) */
static uint8_t ind_host_leds = 0U;
static uint8_t ind_last_layer = 0U;
static uint8_t ind_last_profile = 0U;

/* Reactive state tracked across all 61 keys */
static uint8_t key_reactive_level[NUM_KEYS];
static bool key_prev_pressed[NUM_KEYS];
static bitmap_t key_latched_press[] = MAKE_BITMAP(NUM_KEYS);
static rgb_ripple_t ripples[RGB_MAX_RIPPLES];
static uint8_t next_ripple_slot = 0U;

typedef enum {
  RGB_PWR_ACTIVE = 0,
  RGB_PWR_CHIP_SLEEP,
  RGB_PWR_HW_OFF,
  RGB_PWR_WAKING,
} rgb_pwr_state_t;

static uint32_t last_frame_ms = 0U;
static uint32_t last_anim_ms = 0U;
static uint32_t last_fade_ms = 0U;
static uint32_t anim_phase = 0U;
static bool dirty = true;
static bool force_flush = true;
static bool reactive_fade_active = false;
static bool reactive_ripple_active = false;
static bool reactive_latched_pending = false;
static bool reactive_was_active = false;
static bool suspended_active = false;
static bool suspended_blanked = false;
static rgb_pwr_state_t pwr_state = RGB_PWR_ACTIVE;
static bool pending_chip_sleep = false;
static bool pending_hw_off = false;
static uint8_t last_applied_gccr = RGB_GCCR_MAX;
static uint8_t brownout_reduction = 0U;
static bool brownout_prev = false;
static uint32_t brownout_step_ms = 0U;
static uint32_t brownout_clear_ms = 0U;
static bool save_pending = false;
static uint32_t save_due_ms = 0U;
static bool ind_save_pending = false;
static uint32_t ind_save_due_ms = 0U;

static void rgb_schedule_save(void) {
  save_pending = true;
  save_due_ms = timer_read();
}

static void rgb_schedule_ind_save(void) {
  ind_save_pending = true;
  ind_save_due_ms = timer_read();
}

static void rgb_indicators_set_defaults(void) {
  rgb_indicators = (rgb_indicators_t){
      .flags = (uint8_t)RGB_IND_VALID_FLAGS_MASK, /* 0x3F */
      .reserved = 0U,
      .caps_color = {0xFFU, 0xFFU, 0xFFU},
      .fn_layer_color =
          {
              {0x00U, 0xD4U, 0xFFU},
              {0xC0U, 0x84U, 0xFCU},
              {0x34U, 0xD3U, 0x99U},
          },
      .group_nav_color = {0xFFU, 0xC4U, 0x00U},
      .group_fkey_color = {0x38U, 0xBDU, 0xF8U},
      .group_media_color = {0x34U, 0xD3U, 0x99U},
      .group_sys_color = {0xC0U, 0x84U, 0xFCU},
  };
}

static bool rgb_validate_config(const rgb_global_state_t *st,
                                const rgb_layer_t layers[RGB_MAX_LAYERS]) {
  if (st->base_mode > RGB_BASE_PER_KEY || st->base_dir > RGB_DIR_RADIAL)
    return false;
  for (uint32_t i = 0; i < RGB_MAX_LAYERS; i++) {
    if (layers[i].type > RGB_FX_RT_DEPTH ||
        layers[i].blend > RGB_BLEND_OVERRIDE ||
        layers[i].dir > RGB_DIR_RADIAL)
      return false;
  }
  return true;
}

static bool rgb_load_from_flash(void) {
  union {
    rgb_persist_t v2;
    rgb_persist_v1_t v1;
  } __attribute__((aligned(4))) rec;

  if (!wear_leveling_read(RGB_WL_ADDR, &rec, sizeof(rec)))
    return false;

  if (rec.v2.magic == RGB_PERSIST_MAGIC_V2) {
    const uint32_t calc =
        crc32_compute(&rec.v2.state, RGB_PERSIST_V2_CRC_LEN, 0U);
    if (calc != rec.v2.crc32)
      return false;
    if (!rgb_validate_config(&rec.v2.state, rec.v2.layers))
      return false;
    rgb_state = rec.v2.state;
    memcpy(rgb_layers, rec.v2.layers, sizeof(rgb_layers));
    memcpy(per_key_colors, rec.v2.per_key, sizeof(per_key_colors));
    return true;
  }

  if (rec.v1.magic == RGB_PERSIST_MAGIC_V1) {
    const uint32_t calc =
        crc32_compute(&rec.v1, offsetof(rgb_persist_v1_t, crc32), 0U);
    if (calc != rec.v1.crc32)
      return false;
    if (!rgb_validate_config(&rec.v1.state, rec.v1.layers))
      return false;
    rgb_state = rec.v1.state;
    memcpy(rgb_layers, rec.v1.layers, sizeof(rgb_layers));
    memcpy(per_key_colors, rec.v1.per_key, sizeof(per_key_colors));
    /* Migrate legacy RGB1 seamlessly to low-wear RGB2 on next debounced save */
    rgb_schedule_save();
    return true;
  }

  return false;
}

static bool rgb_save_now(void) {
  rgb_persist_t rec;
  memset(&rec, 0, sizeof(rec));
  rec.magic = RGB_PERSIST_MAGIC_V2;
  rec.state = rgb_state;
  memcpy(rec.layers, rgb_layers, sizeof(rec.layers));
  memcpy(rec.per_key, per_key_colors, sizeof(rec.per_key));
  rec.crc32 = crc32_compute(&rec.state, RGB_PERSIST_V2_CRC_LEN, 0U);
  return wear_leveling_write(RGB_WL_ADDR, &rec, sizeof(rec));
}

static bool rgb_ind_load_from_flash(void) {
  rgb_ind_persist_t rec;
  if (!wear_leveling_read(RGB_IND_WL_ADDR, &rec, sizeof(rec)))
    return false;
  if (rec.magic != RGB_IND_PERSIST_MAGIC)
    return false;
  const uint32_t calc =
      crc32_compute(&rec.indicators, sizeof(rgb_indicators_t), 0U);
  if (calc != rec.crc32)
    return false;
  if (rec.indicators.reserved != 0U ||
      (rec.indicators.flags & (uint8_t)~RGB_IND_VALID_FLAGS_MASK) != 0U)
    return false;
  rgb_indicators = rec.indicators;
  return true;
}

static bool rgb_ind_save_now(void) {
  rgb_ind_persist_t rec;
  memset(&rec, 0, sizeof(rec));
  rec.magic = RGB_IND_PERSIST_MAGIC;
  rec.indicators = rgb_indicators;
  rec.indicators.flags &= (uint8_t)RGB_IND_VALID_FLAGS_MASK;
  rec.indicators.reserved = 0U;
  rec.crc32 = crc32_compute(&rec.indicators, sizeof(rgb_indicators_t), 0U);
  return wear_leveling_write(RGB_IND_WL_ADDR, &rec, sizeof(rec));
}

static void rgb_flush_save_if_due(uint32_t now_ms) {
  // Bug #7: defer flash saves while any key has active travel so wear-leveling
  // writes never stall mid-game scanning. Suspend/reboot/bootloader still flush
  // immediately via rgb_flush_pending_saves().
  if (matrix_has_active_travel()) {
    return;
  }
  if (save_pending && (now_ms - save_due_ms) >= RGB_SAVE_DEBOUNCE_MS) {
    save_pending = false;
    (void)rgb_save_now();
  }
  if (ind_save_pending && (now_ms - ind_save_due_ms) >= RGB_SAVE_DEBOUNCE_MS) {
    ind_save_pending = false;
    (void)rgb_ind_save_now();
  }
}

void rgb_flush_pending_saves(void) {
  if (save_pending) {
    save_pending = false;
    (void)rgb_save_now();
  }
  if (ind_save_pending) {
    ind_save_pending = false;
    (void)rgb_ind_save_now();
  }
}

HMK_RAMFUNC bool rgb_needs_immediate_poll(void) {
  return rgb_render_ctx.active || rgb_hw_dma_in_flight() || pending_hw_off ||
         pending_chip_sleep;
}

bool rgb_is_tachyon_active(void) {
  return rgb_state.tachyon_mode != 0U;
}

static bool rgb_tachyon_indicators_enabled(void) {
  return ((rgb_indicators.flags & RGB_IND_SHOW_IN_TACHYON) != 0U) &&
         (((rgb_indicators.flags & RGB_IND_CAPS_EN) != 0U) ||
          ((rgb_indicators.flags & RGB_IND_FN_EN) != 0U));
}

static void rgb_clear_reactive_state(void) {
  memset(key_reactive_level, 0, sizeof(key_reactive_level));
  memset(key_prev_pressed, 0, sizeof(key_prev_pressed));
  memset(key_latched_press, 0, sizeof(key_latched_press));
  memset(ripples, 0, sizeof(ripples));
  next_ripple_slot = 0U;
  reactive_fade_active = false;
  reactive_ripple_active = false;
  reactive_latched_pending = false;
  reactive_was_active = false;
}

/* Precomputed exact perceptual gamma table: (v * v + 127) / 255 */
static const uint8_t gamma_lut[256] = {
      0U,   0U,   0U,   0U,   0U,   0U,   0U,   0U,   0U,   0U,   0U,   0U,   1U,   1U,   1U,   1U,
      1U,   1U,   1U,   1U,   2U,   2U,   2U,   2U,   2U,   2U,   3U,   3U,   3U,   3U,   4U,   4U,
      4U,   4U,   5U,   5U,   5U,   5U,   6U,   6U,   6U,   7U,   7U,   7U,   8U,   8U,   8U,   9U,
      9U,   9U,  10U,  10U,  11U,  11U,  11U,  12U,  12U,  13U,  13U,  14U,  14U,  15U,  15U,  16U,
     16U,  17U,  17U,  18U,  18U,  19U,  19U,  20U,  20U,  21U,  21U,  22U,  23U,  23U,  24U,  24U,
     25U,  26U,  26U,  27U,  28U,  28U,  29U,  30U,  30U,  31U,  32U,  32U,  33U,  34U,  35U,  35U,
     36U,  37U,  38U,  38U,  39U,  40U,  41U,  42U,  42U,  43U,  44U,  45U,  46U,  47U,  47U,  48U,
     49U,  50U,  51U,  52U,  53U,  54U,  55U,  56U,  56U,  57U,  58U,  59U,  60U,  61U,  62U,  63U,
     64U,  65U,  66U,  67U,  68U,  69U,  70U,  71U,  73U,  74U,  75U,  76U,  77U,  78U,  79U,  80U,
     81U,  82U,  84U,  85U,  86U,  87U,  88U,  89U,  91U,  92U,  93U,  94U,  95U,  97U,  98U,  99U,
    100U, 102U, 103U, 104U, 105U, 107U, 108U, 109U, 111U, 112U, 113U, 115U, 116U, 117U, 119U, 120U,
    121U, 123U, 124U, 126U, 127U, 128U, 130U, 131U, 133U, 134U, 136U, 137U, 139U, 140U, 142U, 143U,
    145U, 146U, 148U, 149U, 151U, 152U, 154U, 155U, 157U, 158U, 160U, 162U, 163U, 165U, 166U, 168U,
    170U, 171U, 173U, 175U, 176U, 178U, 180U, 181U, 183U, 185U, 186U, 188U, 190U, 192U, 193U, 195U,
    197U, 199U, 200U, 202U, 204U, 206U, 207U, 209U, 211U, 213U, 215U, 217U, 218U, 220U, 222U, 224U,
    226U, 228U, 230U, 232U, 233U, 235U, 237U, 239U, 241U, 243U, 245U, 247U, 249U, 251U, 253U, 255U,
};

/* 1-cycle LUT perceptual gamma: exact (v * v + 127) / 255 with zero UDIV */
static inline uint8_t rgb_gamma(uint8_t v) {
  return gamma_lut[v];
}

/* Exact for all 0..255 x 0..255 with zero UDIV */
static inline uint8_t scale8(uint8_t a, uint8_t b) {
  return (uint8_t)((((uint32_t)a * (uint32_t)b + 128U) * 257U) >> 16U);
}

static inline uint8_t lerp8(uint8_t a, uint8_t b, uint8_t t) {
  const uint32_t inv_t = 255U - (uint32_t)t;
  return (uint8_t)((((uint32_t)a * inv_t + (uint32_t)b * (uint32_t)t + 128U) *
                    257U) >>
                   16U);
}

static inline rgb_color_t lerp_color(rgb_color_t a, rgb_color_t b, uint8_t t) {
  return (rgb_color_t){
      .r = lerp8(a.r, b.r, t),
      .g = lerp8(a.g, b.g, t),
      .b = lerp8(a.b, b.b, t),
  };
}

/* Precomputed 256-entry raised-cosine LUT: round((1 - cos(2*pi*x/256))/2*255).
 * Eliminates ~122 32-bit UDIVs/frame in dual-wave & breathing layers and fixes
 * the legacy sin8_approx /(255*255) scaling bug that crushed output to 0..1. */
static const uint8_t sin8_lut[256] = {
      0U,   0U,   0U,   0U,   1U,   1U,   1U,   2U,   2U,   3U,   4U,   5U,   5U,   6U,   7U,   9U,
     10U,  11U,  12U,  14U,  15U,  17U,  18U,  20U,  21U,  23U,  25U,  27U,  29U,  31U,  33U,  35U,
     37U,  40U,  42U,  44U,  47U,  49U,  52U,  54U,  57U,  59U,  62U,  65U,  67U,  70U,  73U,  76U,
     79U,  82U,  85U,  88U,  90U,  93U,  97U, 100U, 103U, 106U, 109U, 112U, 115U, 118U, 121U, 124U,
    127U, 131U, 134U, 137U, 140U, 143U, 146U, 149U, 152U, 155U, 158U, 162U, 165U, 167U, 170U, 173U,
    176U, 179U, 182U, 185U, 188U, 190U, 193U, 196U, 198U, 201U, 203U, 206U, 208U, 211U, 213U, 215U,
    218U, 220U, 222U, 224U, 226U, 228U, 230U, 232U, 234U, 235U, 237U, 238U, 240U, 241U, 243U, 244U,
    245U, 246U, 248U, 249U, 250U, 250U, 251U, 252U, 253U, 253U, 254U, 254U, 254U, 255U, 255U, 255U,
    255U, 255U, 255U, 255U, 254U, 254U, 254U, 253U, 253U, 252U, 251U, 250U, 250U, 249U, 248U, 246U,
    245U, 244U, 243U, 241U, 240U, 238U, 237U, 235U, 234U, 232U, 230U, 228U, 226U, 224U, 222U, 220U,
    218U, 215U, 213U, 211U, 208U, 206U, 203U, 201U, 198U, 196U, 193U, 190U, 188U, 185U, 182U, 179U,
    176U, 173U, 170U, 167U, 165U, 162U, 158U, 155U, 152U, 149U, 146U, 143U, 140U, 137U, 134U, 131U,
    128U, 124U, 121U, 118U, 115U, 112U, 109U, 106U, 103U, 100U,  97U,  93U,  90U,  88U,  85U,  82U,
     79U,  76U,  73U,  70U,  67U,  65U,  62U,  59U,  57U,  54U,  52U,  49U,  47U,  44U,  42U,  40U,
     37U,  35U,  33U,  31U,  29U,  27U,  25U,  23U,  21U,  20U,  18U,  17U,  15U,  14U,  12U,  11U,
     10U,   9U,   7U,   6U,   5U,   5U,   4U,   3U,   2U,   2U,   1U,   1U,   1U,   0U,   0U,   0U,
};

static inline uint8_t sin8_approx(uint8_t x) {
  return sin8_lut[x];
}

/* Fast integer HSV (S=255, V=255) hue wheel: h in 0..255 */
static rgb_color_t hue_to_rgb(uint8_t h) {
  const uint8_t region = h / 43U;
  const uint8_t rem = (uint8_t)((h - region * 43U) * 6U);
  switch (region) {
  case 0U:
    return (rgb_color_t){255U, rem, 0U};
  case 1U:
    return (rgb_color_t){(uint8_t)(255U - rem), 255U, 0U};
  case 2U:
    return (rgb_color_t){0U, 255U, rem};
  case 3U:
    return (rgb_color_t){0U, (uint8_t)(255U - rem), 255U};
  case 4U:
    return (rgb_color_t){rem, 0U, 255U};
  default:
    return (rgb_color_t){255U, 0U, (uint8_t)(255U - rem)};
  }
}

/* Spatial coordinate 0..255 along requested direction (1-cycle LUT, zero UDIV) */
static inline uint8_t led_dir_coord(uint32_t led_idx, uint8_t dir) {
  switch (dir) {
  case RGB_DIR_LEFT_TO_RIGHT:
    return x_coord[led_idx];
  case RGB_DIR_RIGHT_TO_LEFT:
    return (uint8_t)(255U - x_coord[led_idx]);
  case RGB_DIR_TOP_TO_BOTTOM:
    return y_coord[led_idx];
  case RGB_DIR_BOTTOM_TO_TOP:
    return (uint8_t)(255U - y_coord[led_idx]);
  case RGB_DIR_RADIAL:
    return radial_coord[led_idx];
  default:
    return x_coord[led_idx];
  }
}

static rgb_color_t blend_pixel(rgb_color_t dst, rgb_color_t src, uint8_t alpha,
                               uint8_t mode) {
  if (alpha == 0U)
    return dst;

  switch (mode) {
  case RGB_BLEND_ADD: {
    const uint32_t r = (uint32_t)dst.r + scale8(src.r, alpha);
    const uint32_t g = (uint32_t)dst.g + scale8(src.g, alpha);
    const uint32_t b = (uint32_t)dst.b + scale8(src.b, alpha);
    return (rgb_color_t){
        .r = (uint8_t)(r > 255U ? 255U : r),
        .g = (uint8_t)(g > 255U ? 255U : g),
        .b = (uint8_t)(b > 255U ? 255U : b),
    };
  }
  case RGB_BLEND_SCREEN: {
    const uint8_t sr = scale8(src.r, alpha);
    const uint8_t sg = scale8(src.g, alpha);
    const uint8_t sb = scale8(src.b, alpha);
    return (rgb_color_t){
        .r = (uint8_t)(255U - scale8((uint8_t)(255U - dst.r), (uint8_t)(255U - sr))),
        .g = (uint8_t)(255U - scale8((uint8_t)(255U - dst.g), (uint8_t)(255U - sg))),
        .b = (uint8_t)(255U - scale8((uint8_t)(255U - dst.b), (uint8_t)(255U - sb))),
    };
  }
  case RGB_BLEND_OVERRIDE:
    return (rgb_color_t){
        .r = scale8(src.r, alpha),
        .g = scale8(src.g, alpha),
        .b = scale8(src.b, alpha),
    };
  case RGB_BLEND_ALPHA:
  default:
    return lerp_color(dst, src, alpha);
  }
}

static bool has_continuous_anim_layers(void) {
  if (rgb_state.tachyon_mode)
    return false;
  for (uint32_t i = 0U; i < RGB_MAX_LAYERS; i++) {
    if (rgb_layers[i].opacity == 0U)
      continue;
    if (rgb_layers[i].type == RGB_FX_WAVE_RAINBOW ||
        rgb_layers[i].type == RGB_FX_WAVE_DUAL ||
        rgb_layers[i].type == RGB_FX_BREATHING) {
      return true;
    }
  }
  return false;
}

static bool has_rt_depth_layer(void) {
  if (rgb_state.tachyon_mode)
    return false;
  for (uint32_t i = 0U; i < RGB_MAX_LAYERS; i++) {
    if (rgb_layers[i].opacity > 0U && rgb_layers[i].type == RGB_FX_RT_DEPTH)
      return true;
  }
  return false;
}

static bool has_fade_layer(void) {
  if (rgb_state.tachyon_mode)
    return false;
  for (uint32_t i = 0U; i < RGB_MAX_LAYERS; i++) {
    if (rgb_layers[i].opacity > 0U &&
        rgb_layers[i].type == RGB_FX_REACTIVE_FADE) {
      return true;
    }
  }
  return false;
}

static bool has_ripple_layer(void) {
  if (rgb_state.tachyon_mode)
    return false;
  for (uint32_t i = 0U; i < RGB_MAX_LAYERS; i++) {
    if (rgb_layers[i].opacity > 0U &&
        rgb_layers[i].type == RGB_FX_REACTIVE_RIPPLE) {
      return true;
    }
  }
  return false;
}

HMK_RAMFUNC void rgb_notify_key_press(uint8_t key) {
  if (key >= NUM_KEYS)
    return;
  if ((rgb_layer_caps_mask & (RGB_CAP_FADE | RGB_CAP_RIPPLE)) == 0U)
    return;
  bitmap_set(key_latched_press, key, 1U);
  reactive_latched_pending = true;
}

void rgb_notify_host_leds(uint8_t leds) {
  const bool prev_caps = (ind_host_leds & 0x02U) != 0U;
  const bool next_caps = (leds & 0x02U) != 0U;
  ind_host_leds = leds;
  if (prev_caps == next_caps)
    return;
  if ((rgb_indicators.flags & RGB_IND_CAPS_EN) == 0U)
    return;
  if (rgb_state.tachyon_mode &&
      (rgb_indicators.flags & RGB_IND_SHOW_IN_TACHYON) == 0U)
    return;
  dirty = true;
}

void rgb_notify_layer_change(void) {
  const uint8_t next_layer = layout_get_active_layer();
  const uint8_t next_profile = eeconfig->current_profile;
  const bool layer_changed = (next_layer != ind_last_layer);
  const bool profile_changed = (next_profile != ind_last_profile);
  ind_last_layer = next_layer;
  ind_last_profile = next_profile;

  if (!layer_changed && !profile_changed)
    return;
  if (rgb_state.tachyon_mode &&
      (rgb_indicators.flags & RGB_IND_SHOW_IN_TACHYON) == 0U)
    return;

  if (layer_changed && (rgb_indicators.flags & RGB_IND_FN_EN) != 0U) {
    dirty = true;
    return;
  }

  if (profile_changed) {
    if (((rgb_indicators.flags & RGB_IND_FN_EN) != 0U && next_layer >= 1U) ||
        ((rgb_indicators.flags & RGB_IND_CAPS_EN) != 0U &&
         (ind_host_leds & 0x02U) != 0U)) {
      dirty = true;
    }
  }
}

void rgb_notify_keymap_change(void) {
  if (rgb_state.tachyon_mode &&
      (rgb_indicators.flags & RGB_IND_SHOW_IN_TACHYON) == 0U)
    return;
  const uint8_t active_layer = layout_get_active_layer();
  if (((rgb_indicators.flags & RGB_IND_FN_EN) != 0U && active_layer >= 1U) ||
      ((rgb_indicators.flags & RGB_IND_CAPS_EN) != 0U &&
       (ind_host_leds & 0x02U) != 0U)) {
    dirty = true;
  }
}

static bool rgb_is_key_mapped_on_layer(uint8_t layer, uint8_t key) {
  const uint8_t kc = CURRENT_PROFILE.keymap[layer][key];
  return (kc != KC_NO && kc != KC_TRANSPARENT && kc != SP_BOOT) ||
         layout_key_has_advanced(layer, key);
}

static rgb_color_t rgb_classify_fn_key(uint8_t kc, rgb_color_t fallback) {
  /* Nav & Arrows */
  if (kc == KC_UP || kc == KC_DOWN || kc == KC_LEFT || kc == KC_RIGHT ||
      kc == KC_INSERT || kc == KC_HOME || kc == KC_PAGE_UP ||
      kc == KC_DELETE || kc == KC_END || kc == KC_PAGE_DOWN ||
      kc == KC_PRINT_SCREEN || kc == KC_SCROLL_LOCK || kc == KC_PAUSE) {
    return rgb_indicators.group_nav_color;
  }

  /* Function keys F1..F24 */
  if ((kc >= KC_F1 && kc <= KC_F12) || (kc >= KC_F13 && kc <= KC_F24)) {
    return rgb_indicators.group_fkey_color;
  }

  /* Consumer / Media / Volume / Brightness / System / Mouse */
  if (IS_CONSUMER_KEYCODE(kc) || IS_SYSTEM_KEYCODE(kc) ||
      IS_MOUSE_KEYCODE(kc)) {
    return rgb_indicators.group_media_color;
  }

  /* Profiles, Momentary Layers, Layer Lock, Key Lock */
  if ((kc >= SP_PF_MIN && kc <= SP_PF_MAX) ||
      (kc >= SP_MO_MIN && kc <= SP_MO_MAX) || kc == SP_PROFILE_SWAP ||
      kc == SP_PROFILE_NEXT || kc == SP_LAYER_LOCK || kc == SP_KEY_LOCK) {
    return rgb_indicators.group_sys_color;
  }

  return fallback;
}

static void update_reactive_events(uint32_t now_ms, bool do_fade,
                                   bool do_ripple, bool decay_fade) {
  if (!do_fade && !do_ripple)
    return;

  bool any_fade = false;
  bool any_ripple = false;
  reactive_latched_pending = false;

  for (uint32_t k = 0U; k < NUM_KEYS; k++) {
    const bool pressed = key_matrix[k].is_pressed;
    const bool latched = bitmap_get(key_latched_press, k) != 0U;
    if (latched)
      bitmap_set(key_latched_press, k, 0U);

    if (pressed || latched) {
      if (do_fade) {
        key_reactive_level[k] = 255U;
        any_fade = true;
      }
      if (do_ripple && (latched || !key_prev_pressed[k])) {
        /* Direct 1:1 index into rgb_led_hw_map[k] (key_idx == led_idx) */
        ripples[next_ripple_slot] = (rgb_ripple_t){
            .x = rgb_led_hw_map[k].x,
            .y = rgb_led_hw_map[k].y,
            .start_ms = now_ms,
            .active = true,
        };
        next_ripple_slot =
            (uint8_t)((next_ripple_slot + 1U) % RGB_MAX_RIPPLES);
        any_ripple = true;
      }
    } else if (do_fade && key_reactive_level[k] > 0U) {
      if (decay_fade) {
        key_reactive_level[k] = (key_reactive_level[k] > 10U)
                                    ? (uint8_t)(key_reactive_level[k] - 10U)
                                    : 0U;
      }
      if (key_reactive_level[k] > 0U)
        any_fade = true;
    }
    key_prev_pressed[k] = pressed;
  }

  if (do_ripple) {
    for (uint32_t r = 0U; r < RGB_MAX_RIPPLES; r++) {
      if (ripples[r].active) {
        if ((now_ms - ripples[r].start_ms) > 1500U) {
          ripples[r].active = false;
        } else {
          any_ripple = true;
        }
      }
    }
  }

  reactive_fade_active = do_fade && any_fade;
  reactive_ripple_active = do_ripple && any_ripple;
}

static bool frame_is_all_zero(const rgb_color_t frame[RGB_LED_COUNT]) {
  for (uint32_t i = 0U; i < RGB_LED_COUNT; i++) {
    if ((frame[i].r | frame[i].g | frame[i].b) != 0U)
      return false;
  }
  return true;
}

static inline uint8_t rgb_base_brightness(void) {
  const uint8_t cap =
      rgb_state.brightness_unlock ? 255U : RGB_SOFT_BRIGHTNESS_CAP;
  return (rgb_state.brightness > cap) ? cap : rgb_state.brightness;
}

static inline uint8_t rgb_effective_brightness(uint8_t base_brightness) {
  if (base_brightness == 0U)
    return 0U;
  if (brownout_reduction == 0U || base_brightness <= RGB_BROWNOUT_MIN_BRIGHT)
    return base_brightness;
  const uint8_t max_red = (uint8_t)(base_brightness - RGB_BROWNOUT_MIN_BRIGHT);
  const uint8_t red =
      (brownout_reduction > max_red) ? max_red : brownout_reduction;
  return (uint8_t)(base_brightness - red);
}

HMK_RAMFUNC bool rgb_idle_skip(void) {
  if (rgb_render_ctx.active || dirty || force_flush || pending_hw_off ||
      pending_chip_sleep || pwr_state == RGB_PWR_WAKING ||
      rgb_hw_dma_in_flight()) {
    return false;
  }
  if (suspended_active != tud_suspended()) {
    return false;
  }
  if ((save_pending || ind_save_pending) && !matrix_has_active_travel_fast()) {
    return false;
  }
  if (analog_is_brownout() != brownout_prev || brownout_reduction > 0U) {
    return false;
  }
  if (rgb_state.tachyon_mode != 0U) {
    return true;
  }
  if (rgb_effective_brightness(rgb_base_brightness()) == 0U) {
    return (pwr_state == RGB_PWR_HW_OFF);
  }
  const uint8_t caps = rgb_layer_caps_mask;
  if ((caps & RGB_CAP_CONTINUOUS) == 0U && !reactive_was_active &&
      !reactive_fade_active && !reactive_ripple_active &&
      !reactive_latched_pending &&
      !((caps & RGB_CAP_RT_DEPTH) != 0U && matrix_has_active_travel_fast())) {
    return true;
  }
  return false;
}

static bool rgb_update_brownout(uint32_t now_ms, uint8_t base_brightness) {
  const bool brownout = analog_is_brownout();
  if (brownout) {
    if (!brownout_prev) {
      brownout_prev = true;
      brownout_step_ms = now_ms;
      const uint8_t eff = rgb_effective_brightness(base_brightness);
      if (eff > RGB_BROWNOUT_MIN_BRIGHT) {
        const uint8_t room = (uint8_t)(eff - RGB_BROWNOUT_MIN_BRIGHT);
        const uint8_t delta =
            (room < RGB_BROWNOUT_STEP) ? room : RGB_BROWNOUT_STEP;
        brownout_reduction = (uint8_t)(brownout_reduction + delta);
        return true;
      }
      return false;
    }
    if ((now_ms - brownout_step_ms) >= RGB_BROWNOUT_STEP_MS) {
      brownout_step_ms = now_ms;
      const uint8_t eff = rgb_effective_brightness(base_brightness);
      if (eff > RGB_BROWNOUT_MIN_BRIGHT) {
        const uint8_t room = (uint8_t)(eff - RGB_BROWNOUT_MIN_BRIGHT);
        const uint8_t delta =
            (room < RGB_BROWNOUT_STEP) ? room : RGB_BROWNOUT_STEP;
        brownout_reduction = (uint8_t)(brownout_reduction + delta);
        return true;
      }
    }
    return false;
  }

  if (brownout_prev) {
    brownout_prev = false;
    brownout_clear_ms = now_ms;
    brownout_step_ms = now_ms;
  }
  if (brownout_reduction > 0U &&
      (now_ms - brownout_clear_ms) >= RGB_BROWNOUT_RECOVER_MS &&
      (now_ms - brownout_step_ms) >= RGB_BROWNOUT_STEP_MS) {
    brownout_step_ms = now_ms;
    brownout_reduction =
        (brownout_reduction > RGB_BROWNOUT_STEP)
            ? (uint8_t)(brownout_reduction - RGB_BROWNOUT_STEP)
            : 0U;
    return true;
  }
  return false;
}

static __attribute__((optimize("O2"))) void
render_frame_prepare(uint32_t now_ms, uint8_t pwm_brightness, bool do_rt,
                     bool do_fade, bool do_ripple) {
  rgb_render_ctx.active = true;
  rgb_render_ctx.cursor = 0U;
  rgb_render_ctx.pwm_brightness = pwm_brightness;
  rgb_render_ctx.now_ms = now_ms;
  rgb_render_ctx.do_rt = do_rt;
  rgb_render_ctx.do_fade = do_fade;
  rgb_render_ctx.do_ripple = do_ripple;

  for (uint32_t li = 0U; li < RGB_MAX_LAYERS; li++) {
    rgb_render_ctx.layer_active[li] = false;
    if (rgb_state.tachyon_mode != 0U)
      continue;
    const rgb_layer_t *layer = &rgb_layers[li];
    if (layer->type == RGB_FX_NONE || layer->opacity == 0U)
      continue;

    const uint32_t width = (layer->width == 0U) ? 1U : layer->width;
    const uint32_t speed_step = ((uint32_t)layer->speed * anim_phase) >> 6;
    rgb_render_ctx.width[li] = width;
    rgb_render_ctx.speed_step[li] = speed_step;

    if (layer->type == RGB_FX_BREATHING) {
      const uint8_t breath = sin8_approx((uint8_t)speed_step);
      rgb_render_ctx.breath_src[li] =
          lerp_color(layer->color_a, layer->color_b, breath);
      rgb_render_ctx.breath_alpha[li] = scale8(layer->opacity, breath);
      if (rgb_render_ctx.breath_alpha[li] == 0U)
        continue;
    } else if (layer->type == RGB_FX_REACTIVE_RIPPLE) {
      bool any_ripple = false;
      rgb_render_ctx.ripple_band[li] = (width < 12U) ? 12U : width;
      for (uint32_t r = 0U; r < RGB_MAX_RIPPLES; r++) {
        rgb_render_ctx.ripple_radius[li][r] = 0U;
        if (ripples[r].active) {
          const uint32_t elapsed = now_ms - ripples[r].start_ms;
          rgb_render_ctx.ripple_radius[li][r] =
              (elapsed * (uint32_t)(layer->speed + 32U)) >> 9;
          any_ripple = true;
        }
      }
      if (!any_ripple)
        continue;
    }
    rgb_render_ctx.layer_active[li] = true;
  }

  rgb_render_ctx.fn_overlay_active = false;
  rgb_render_ctx.caps_overlay_active = false;
  rgb_render_ctx.caps_fallback_key28 = false;
  if (!rgb_state.tachyon_mode ||
      (rgb_indicators.flags & RGB_IND_SHOW_IN_TACHYON) != 0U) {
    const uint8_t active_layer = layout_get_active_layer();
    rgb_render_ctx.active_layer = active_layer;
    const bool fn_on = ((rgb_indicators.flags & RGB_IND_FN_EN) != 0U) &&
                       (active_layer >= 1U) && (active_layer < NUM_LAYERS);
    rgb_render_ctx.fn_overlay_active = fn_on;
    if (fn_on) {
      const uint8_t color_idx =
          (active_layer - 1U < 3U) ? (uint8_t)(active_layer - 1U) : 2U;
      rgb_render_ctx.fn_layer_color = rgb_indicators.fn_layer_color[color_idx];
      rgb_render_ctx.fn_trigger_kc = (uint8_t)MO(active_layer);
      rgb_render_ctx.fn_smart_groups =
          (rgb_indicators.flags & RGB_IND_FN_SMART_GROUPS) != 0U;
      rgb_render_ctx.fn_dim_unmapped =
          (rgb_indicators.flags & RGB_IND_FN_DIM_UNMAPPED) != 0U;
      rgb_render_ctx.fn_active_pf_hl =
          (rgb_indicators.flags & RGB_IND_ACTIVE_PROFILE) != 0U;
      rgb_render_ctx.cur_profile = eeconfig->current_profile;
    }
    if ((rgb_indicators.flags & RGB_IND_CAPS_EN) != 0U &&
        (ind_host_leds & 0x02U) != 0U) {
      rgb_render_ctx.caps_overlay_active = true;
      bool found_caps = false;
      for (uint32_t k = 0U; k < RGB_LED_COUNT; k++) {
        if (CURRENT_PROFILE.keymap[0][k] == KC_CAPS_LOCK) {
          found_caps = true;
          break;
        }
      }
      rgb_render_ctx.caps_fallback_key28 = !found_caps;
    }
  }
}

static __attribute__((optimize("O2"))) void
render_frame_chunk(uint32_t start, uint32_t end) {
  const uint8_t pwm_brightness = rgb_render_ctx.pwm_brightness;

  for (uint32_t i = start; i < end; i++) {
    /* 1. Base layer */
    rgb_color_t c = {0U, 0U, 0U};
    switch (rgb_state.base_mode) {
    case RGB_BASE_SOLID:
      c = rgb_state.base_color_a;
      break;
    case RGB_BASE_GRADIENT: {
      const uint8_t coord = led_dir_coord(i, rgb_state.base_dir);
      c = lerp_color(rgb_state.base_color_a, rgb_state.base_color_b, coord);
      break;
    }
    case RGB_BASE_PER_KEY:
      c = per_key_colors[i];
      break;
    case RGB_BASE_OFF:
    default:
      break;
    }

    /* 2. Composite active effect layers */
    for (uint32_t li = 0U; li < RGB_MAX_LAYERS; li++) {
      if (!rgb_render_ctx.layer_active[li])
        continue;
      const rgb_layer_t *layer = &rgb_layers[li];
      const uint32_t width = rgb_render_ctx.width[li];
      const uint32_t speed_step = rgb_render_ctx.speed_step[li];
      rgb_color_t src = {0U, 0U, 0U};
      uint8_t alpha = layer->opacity;

      switch (layer->type) {
      case RGB_FX_WAVE_RAINBOW: {
        const uint8_t coord = led_dir_coord(i, layer->dir);
        const uint8_t hue =
            (uint8_t)((((uint32_t)coord * 255U) / width) - speed_step);
        src = hue_to_rgb(hue);
        break;
      }
      case RGB_FX_WAVE_DUAL: {
        const uint8_t coord = led_dir_coord(i, layer->dir);
        const uint8_t ph =
            (uint8_t)((((uint32_t)coord * 255U) / width) - speed_step);
        src = lerp_color(layer->color_a, layer->color_b, sin8_approx(ph));
        break;
      }
      case RGB_FX_BREATHING:
        src = rgb_render_ctx.breath_src[li];
        alpha = rgb_render_ctx.breath_alpha[li];
        break;
      case RGB_FX_REACTIVE_FADE: {
        const uint8_t k = rgb_led_hw_map[i].key_idx;
        const uint8_t lvl = key_reactive_level[k];
        src = lerp_color(layer->color_b, layer->color_a, lvl);
        alpha = scale8(layer->opacity, lvl);
        break;
      }
      case RGB_FX_REACTIVE_RIPPLE: {
        uint8_t peak = 0U;
        const uint32_t ripple_band = rgb_render_ctx.ripple_band[li];
        for (uint32_t r = 0U; r < RGB_MAX_RIPPLES; r++) {
          if (!ripples[r].active)
            continue;
          const uint32_t radius = rgb_render_ctx.ripple_radius[li][r];
          const int32_t dx =
              (int32_t)rgb_led_hw_map[i].x - (int32_t)ripples[r].x;
          const int32_t dy =
              ((int32_t)rgb_led_hw_map[i].y - (int32_t)ripples[r].y) * 2;
          const uint32_t adx = (uint32_t)(dx < 0 ? -dx : dx);
          const uint32_t ady = (uint32_t)(dy < 0 ? -dy : dy);
          const uint32_t outer = radius + ripple_band;
          if (adx >= outer || ady >= outer)
            continue;
          if (radius > ripple_band && (adx + ady) <= (radius - ripple_band))
            continue;
          const uint32_t d2 = adx * adx + ady * ady;
          const uint32_t dist =
              (d2 <= 65535U) ? (uint32_t)usqrt16((uint16_t)d2) : usqrt32(d2);
          const uint32_t diff =
              (dist > radius) ? (dist - radius) : (radius - dist);
          if (diff < ripple_band) {
            const uint8_t intensity =
                (uint8_t)(((ripple_band - diff) * 255U) / ripple_band);
            if (intensity > peak)
              peak = intensity;
          }
        }
        src = lerp_color(layer->color_b, layer->color_a, peak);
        alpha = scale8(layer->opacity, peak);
        break;
      }
      case RGB_FX_RT_DEPTH: {
        const uint8_t k = rgb_led_hw_map[i].key_idx;
        const uint8_t dist = key_matrix[k].distance;
        if (dist < 10U) {
          alpha = 0U;
        } else {
          src = lerp_color(layer->color_a, layer->color_b, dist);
          alpha = scale8(layer->opacity, dist);
        }
        break;
      }
      default:
        alpha = 0U;
        break;
      }
      c = blend_pixel(c, src, alpha, layer->blend);
    }

    /* 2.5. Indicator overlays */
    if (rgb_render_ctx.fn_overlay_active) {
      const uint8_t al = rgb_render_ctx.active_layer;
      const uint8_t kc = CURRENT_PROFILE.keymap[al][i];
      if (rgb_is_key_mapped_on_layer(al, (uint8_t)i)) {
        if (rgb_render_ctx.fn_active_pf_hl && kc >= SP_PF_MIN &&
            kc <= SP_PF_MAX &&
            (uint8_t)PF_GET_PROFILE(kc) == rgb_render_ctx.cur_profile) {
          c = (rgb_color_t){0xFFU, 0xFFU, 0xFFU};
        } else if (rgb_render_ctx.fn_smart_groups) {
          c = rgb_classify_fn_key(kc, rgb_render_ctx.fn_layer_color);
        } else {
          c = rgb_render_ctx.fn_layer_color;
        }
      } else if (CURRENT_PROFILE.keymap[0][i] == rgb_render_ctx.fn_trigger_kc) {
        c = rgb_render_ctx.fn_layer_color;
      } else if (rgb_render_ctx.fn_dim_unmapped) {
        c.r = (uint8_t)(c.r >> 3U);
        c.g = (uint8_t)(c.g >> 3U);
        c.b = (uint8_t)(c.b >> 3U);
      }
    }

    if (rgb_render_ctx.caps_overlay_active) {
      const bool is_caps_key =
          (CURRENT_PROFILE.keymap[0][i] == KC_CAPS_LOCK) ||
          (rgb_render_ctx.caps_fallback_key28 && i == 28U);
      if (is_caps_key &&
          (!rgb_render_ctx.fn_overlay_active ||
           !rgb_is_key_mapped_on_layer(rgb_render_ctx.active_layer,
                                       (uint8_t)i))) {
        c = rgb_indicators.caps_color;
      }
    }

    /* 3. Per-channel gamma + GCCR-compensated PWM scale */
    frame_buf[i].r = scale8(rgb_gamma(c.r), pwm_brightness);
    frame_buf[i].g = scale8(rgb_gamma(c.g), pwm_brightness);
    frame_buf[i].b = scale8(rgb_gamma(c.b), pwm_brightness);
  }
}

bool rgb_apply_preset(uint8_t preset_id) {
  if (preset_id >= RGB_PRESET_COUNT)
    return false;

  memset(rgb_layers, 0, sizeof(rgb_layers));
  rgb_state.preset_id = preset_id;

  switch (preset_id) {
  case 0U:
    /* Wootility Signature Amber-Gold + Live RT Touch Glow (Amber -> White) */
    rgb_state.brightness = 166U; /* ~65% safe default */
    rgb_state.tachyon_mode = 0U;
    rgb_state.base_mode = RGB_BASE_SOLID;
    rgb_state.base_dir = RGB_DIR_LEFT_TO_RIGHT;
    rgb_state.base_color_a = (rgb_color_t){0x90U, 0x5CU, 0x00U};
    rgb_state.base_color_b = (rgb_color_t){0x90U, 0x5CU, 0x00U};
    rgb_layers[0] = (rgb_layer_t){
        .type = RGB_FX_RT_DEPTH,
        .blend = RGB_BLEND_ALPHA,
        .dir = RGB_DIR_LEFT_TO_RIGHT,
        .speed = 128U,
        .width = 128U,
        .opacity = 255U,
        .color_a = {0xFFU, 0xC4U, 0x00U},
        .color_b = {0xFFU, 0xFFU, 0xFFU},
    };
    break;

  case 1U:
    /* Signature Deep Teal + Live Rapid Trigger Depth Glow (Cyan -> Gold) */
    rgb_state.brightness = 166U;
    rgb_state.tachyon_mode = 0U;
    rgb_state.base_mode = RGB_BASE_SOLID;
    rgb_state.base_dir = RGB_DIR_LEFT_TO_RIGHT;
    rgb_state.base_color_a = (rgb_color_t){0x08U, 0x60U, 0x70U};
    rgb_state.base_color_b = (rgb_color_t){0x08U, 0x60U, 0x70U};
    rgb_layers[0] = (rgb_layer_t){
        .type = RGB_FX_RT_DEPTH,
        .blend = RGB_BLEND_ALPHA,
        .dir = RGB_DIR_LEFT_TO_RIGHT,
        .speed = 128U,
        .width = 128U,
        .opacity = 255U,
        .color_a = {0x00U, 0xFFU, 0xCCU},
        .color_b = {0xFFU, 0xD0U, 0x00U},
    };
    break;

  case 2U:
    /* Spectrum Rainbow Wave + Live RT White-Gold Press Highlight */
    rgb_state.brightness = 166U;
    rgb_state.tachyon_mode = 0U;
    rgb_state.base_mode = RGB_BASE_OFF;
    rgb_layers[0] = (rgb_layer_t){
        .type = RGB_FX_WAVE_RAINBOW,
        .blend = RGB_BLEND_OVERRIDE,
        .dir = RGB_DIR_LEFT_TO_RIGHT,
        .speed = 96U,
        .width = 200U,
        .opacity = 220U,
    };
    rgb_layers[1] = (rgb_layer_t){
        .type = RGB_FX_RT_DEPTH,
        .blend = RGB_BLEND_ADD,
        .dir = RGB_DIR_LEFT_TO_RIGHT,
        .speed = 128U,
        .width = 128U,
        .opacity = 255U,
        .color_a = {0x80U, 0x80U, 0x80U},
        .color_b = {0xFFU, 0xFFU, 0xFFU},
    };
    break;

  case 3U:
    /* Touch Only (Stealth Dark + Pure Live RT Depth: Electric Cyan -> Magenta) */
    rgb_state.brightness = 178U;
    rgb_state.tachyon_mode = 0U;
    rgb_state.base_mode = RGB_BASE_OFF;
    rgb_layers[0] = (rgb_layer_t){
        .type = RGB_FX_RT_DEPTH,
        .blend = RGB_BLEND_OVERRIDE,
        .dir = RGB_DIR_LEFT_TO_RIGHT,
        .speed = 128U,
        .width = 128U,
        .opacity = 255U,
        .color_a = {0x00U, 0xC0U, 0xFFU},
        .color_b = {0xFFU, 0x20U, 0xB0U},
    };
    break;

  case 4U:
    /* Synthwave Sunset Gradient + Keypress Shockwave Ripple */
    rgb_state.brightness = 166U;
    rgb_state.tachyon_mode = 0U;
    rgb_state.base_mode = RGB_BASE_GRADIENT;
    rgb_state.base_dir = RGB_DIR_LEFT_TO_RIGHT;
    rgb_state.base_color_a = (rgb_color_t){0xFFU, 0x1EU, 0x8EU};
    rgb_state.base_color_b = (rgb_color_t){0x00U, 0xD4U, 0xFFU};
    rgb_layers[0] = (rgb_layer_t){
        .type = RGB_FX_REACTIVE_RIPPLE,
        .blend = RGB_BLEND_ADD,
        .dir = RGB_DIR_RADIAL,
        .speed = 144U,
        .width = 36U,
        .opacity = 255U,
        .color_a = {0xFFU, 0xE0U, 0x40U},
        .color_b = {0x40U, 0x10U, 0x60U},
    };
    break;

  case 5U:
    /* Breathing Ember + Reactive Gold Trails */
    rgb_state.brightness = 166U;
    rgb_state.tachyon_mode = 0U;
    rgb_state.base_mode = RGB_BASE_SOLID;
    rgb_state.base_dir = RGB_DIR_LEFT_TO_RIGHT;
    rgb_state.base_color_a = (rgb_color_t){0x55U, 0x08U, 0x08U};
    rgb_state.base_color_b = (rgb_color_t){0x55U, 0x08U, 0x08U};
    rgb_layers[0] = (rgb_layer_t){
        .type = RGB_FX_BREATHING,
        .blend = RGB_BLEND_ALPHA,
        .dir = RGB_DIR_LEFT_TO_RIGHT,
        .speed = 48U,
        .width = 128U,
        .opacity = 180U,
        .color_a = {0xFFU, 0x38U, 0x00U},
        .color_b = {0x70U, 0x0AU, 0x0AU},
    };
    rgb_layers[1] = (rgb_layer_t){
        .type = RGB_FX_REACTIVE_FADE,
        .blend = RGB_BLEND_ADD,
        .dir = RGB_DIR_LEFT_TO_RIGHT,
        .speed = 128U,
        .width = 128U,
        .opacity = 255U,
        .color_a = {0xFFU, 0xD0U, 0x40U},
        .color_b = {0x90U, 0x20U, 0x00U},
    };
    break;

  case 6U:
    /* Real Tachyon Esports Static (Amber-White, Zero SPI Traffic) */
    rgb_state.brightness = 140U;
    rgb_state.tachyon_mode = 1U;
    rgb_state.base_mode = RGB_BASE_SOLID;
    rgb_state.base_dir = RGB_DIR_LEFT_TO_RIGHT;
    rgb_state.base_color_a = (rgb_color_t){0xFFU, 0xB8U, 0x20U};
    rgb_state.base_color_b = (rgb_color_t){0xFFU, 0xB8U, 0x20U};
    break;

  case 7U:
    /* Lights Out (Tachyon Stealth — Zero LED Draw & Zero SPI Traffic) */
    rgb_state.brightness = 0U;
    rgb_state.tachyon_mode = 1U;
    rgb_state.base_mode = RGB_BASE_OFF;
    rgb_state.base_dir = RGB_DIR_LEFT_TO_RIGHT;
    rgb_state.base_color_a = (rgb_color_t){0x00U, 0x00U, 0x00U};
    rgb_state.base_color_b = (rgb_color_t){0x00U, 0x00U, 0x00U};
    break;

  default:
    return false;
  }

  if (rgb_state.tachyon_mode != 0U) {
    rgb_clear_reactive_state();
  }
  rgb_sync_fast_caps();
  dirty = true;
  analog_refresh_scan_plan();
  rgb_schedule_save();
  return true;
}

static void rgb_reset_runtime_state(void) {
  for (uint32_t i = 0; i < RGB_LED_COUNT; i++) {
    per_key_colors[i] = (rgb_color_t){0x90U, 0x5CU, 0x00U};
  }
  memset(key_reactive_level, 0, sizeof(key_reactive_level));
  memset(key_prev_pressed, 0, sizeof(key_prev_pressed));
  memset(key_latched_press, 0, sizeof(key_latched_press));
  memset(ripples, 0, sizeof(ripples));
  next_ripple_slot = 0U;
  reactive_fade_active = false;
  reactive_ripple_active = false;
  reactive_latched_pending = false;
  reactive_was_active = false;
  rgb_state.brightness_unlock = 0U;
}

bool rgb_reset_to_default(void) {
  rgb_reset_runtime_state();
  rgb_indicators_set_defaults();
  (void)rgb_apply_preset(0U);
  save_pending = false;
  ind_save_pending = false;
  dirty = true;
  force_flush = true;
  const bool ok_rgb = rgb_save_now();
  const bool ok_ind = rgb_ind_save_now();
  return ok_rgb && ok_ind;
}

void rgb_init(void) {
  rgb_reset_runtime_state();
  rgb_indicators_set_defaults();
  memset(prev_frame_buf, 0, sizeof(prev_frame_buf));

  rgb_hw_init();
  if (!rgb_load_from_flash()) {
    (void)rgb_apply_preset(0U);
    save_pending = false; /* don't write flash on fresh default boot */
  }
  if (!rgb_ind_load_from_flash()) {
    rgb_indicators_set_defaults();
    ind_save_pending = false; /* don't write flash on fresh default boot */
  }
  ind_host_leds = hid_get_kb_leds();
  ind_last_layer = layout_get_active_layer();
  ind_last_profile = eeconfig->current_profile;
  dirty = true;
  force_flush = true;
  last_frame_ms = timer_read();
  last_anim_ms = last_frame_ms;
  last_fade_ms = last_frame_ms;
  anim_phase = 0U;
  suspended_active = false;
  suspended_blanked = false;
  pwr_state = RGB_PWR_ACTIVE;
  pending_chip_sleep = false;
  pending_hw_off = false;
  last_applied_gccr = RGB_GCCR_MAX;
  brownout_reduction = 0U;
  brownout_prev = false;
  brownout_step_ms = last_frame_ms;
  brownout_clear_ms = last_frame_ms;
  rgb_render_ctx.active = false;
  rgb_sync_fast_caps();
  analog_refresh_scan_plan();
}

static void rgb_apply_total_current_cap(void) {
  /* P1-T8: Proportional total-frame current cap prevents all-white reactive
   * flashes from sagging the 5V/3.3V Hall rail while preserving exact hue. */
  uint32_t total_rgb = 0UL;
  for (uint32_t i = 0U; i < RGB_LED_COUNT; i++) {
    total_rgb +=
        (uint32_t)frame_buf[i].r + (uint32_t)frame_buf[i].g + (uint32_t)frame_buf[i].b;
  }
  const uint32_t budget = rgb_state.brightness_unlock ? 32000UL : 24000UL;
  if (total_rgb > budget) {
    const uint32_t scale_q8 = (budget << 8U) / total_rgb;
    for (uint32_t i = 0U; i < RGB_LED_COUNT; i++) {
      frame_buf[i].r = (uint8_t)(((uint32_t)frame_buf[i].r * scale_q8) >> 8U);
      frame_buf[i].g = (uint8_t)(((uint32_t)frame_buf[i].g * scale_q8) >> 8U);
      frame_buf[i].b = (uint8_t)(((uint32_t)frame_buf[i].b * scale_q8) >> 8U);
    }
  }
}

static void rgb_commit_rendered_frame(void) {
  rgb_apply_total_current_cap();
  const bool all_zero = frame_is_all_zero(frame_buf);
  const bool frame_changed =
      force_flush ||
      (memcmp(frame_buf, prev_frame_buf, sizeof(frame_buf)) != 0);

  if (all_zero) {
    // True Tachyon Mode: when all LEDs are zero and Tachyon indicators are off,
    // power down AW20216S EN=LOW and gate SPI3 clock instead of chip-sleep.
    const bool full_power_down =
        (rgb_state.tachyon_mode != 0U) && !rgb_tachyon_indicators_enabled();
    if (full_power_down) {
      pending_chip_sleep = false;
      pending_hw_off = true;
      if (!rgb_hw_dma_in_flight()) {
        if (rgb_hw_set_hw_power(false)) {
          memset(prev_frame_buf, 0, sizeof(prev_frame_buf));
          pwr_state = RGB_PWR_HW_OFF;
          pending_hw_off = false;
          force_flush = false;
        }
      }
      dirty = false;
    } else if (frame_changed) {
      if (!rgb_hw_flush(frame_buf))
        return;
      memcpy(prev_frame_buf, frame_buf, sizeof(prev_frame_buf));
      force_flush = false;
      pending_chip_sleep = true;
      dirty = false;
    } else {
      if (pwr_state == RGB_PWR_ACTIVE) {
        pending_chip_sleep = true;
      }
      dirty = false;
    }
  } else {
    pending_chip_sleep = false;
    if (frame_changed || pwr_state == RGB_PWR_CHIP_SLEEP) {
      if (pwr_state == RGB_PWR_CHIP_SLEEP) {
        if (!rgb_hw_set_chip_enable(true))
          return;
        pwr_state = RGB_PWR_ACTIVE;
      }
      if (!rgb_hw_flush(frame_buf))
        return;
      memcpy(prev_frame_buf, frame_buf, sizeof(prev_frame_buf));
      force_flush = false;
    }
    dirty = false;
  }

  const bool still_reactive =
      (rgb_render_ctx.do_rt && matrix_has_active_travel_fast()) ||
      (rgb_render_ctx.do_fade &&
       (reactive_fade_active || reactive_latched_pending)) ||
      (rgb_render_ctx.do_ripple &&
       (reactive_ripple_active || reactive_latched_pending));
  reactive_was_active = still_reactive;
  rgb_render_ctx.active = false;
}

void rgb_task(void) {
  rgb_hw_poll_dma();
  const uint32_t now_ms = timer_read_fast();
  rgb_flush_save_if_due(now_ms);

  /* Turn off LEDs and cut hardware EN cleanly during USB suspend (PC sleep) */
  if (tud_suspended()) {
    rgb_render_ctx.active = false;
    if (!suspended_active) {
      rgb_flush_pending_saves();
      suspended_active = true;
      pending_chip_sleep = false;
      if (pwr_state == RGB_PWR_HW_OFF) {
        suspended_blanked = true;
        pending_hw_off = false;
      } else if (pwr_state == RGB_PWR_WAKING) {
        /* Abort in-progress wake directly without sending any SPI frame */
        suspended_blanked = true;
        pending_hw_off = true;
      } else {
        suspended_blanked = false;
        pending_hw_off = true;
      }
    }

    if (pwr_state == RGB_PWR_HW_OFF)
      return;

    if (!suspended_blanked) {
      if (rgb_hw_is_busy())
        return;
      if (pwr_state == RGB_PWR_CHIP_SLEEP) {
        suspended_blanked = true;
      } else {
        memset(frame_buf, 0, sizeof(frame_buf));
        if (rgb_hw_flush(frame_buf)) {
          memcpy(prev_frame_buf, frame_buf, sizeof(prev_frame_buf));
          suspended_blanked = true;
          pending_hw_off = true;
        }
        return;
      }
    }

    if (!rgb_hw_dma_in_flight()) {
      if (rgb_hw_set_hw_power(false)) {
        pwr_state = RGB_PWR_HW_OFF;
        pending_hw_off = false;
      }
    }
    return;
  }

  if (suspended_active) {
    suspended_active = false;
    suspended_blanked = false;
    pending_hw_off = false;
    pending_chip_sleep = false;
    dirty = true;
    force_flush = true;
    const uint8_t resume_eff =
        rgb_effective_brightness(rgb_base_brightness());
    if (resume_eff > 0U && pwr_state == RGB_PWR_HW_OFF) {
      if (rgb_hw_set_hw_power(true)) {
        pwr_state = RGB_PWR_ACTIVE;
      } else {
        pwr_state = RGB_PWR_WAKING;
      }
    }
  }

  /* Continue an in-progress chunked frame render (16 LEDs/call -> <14 us) */
  if (rgb_render_ctx.active) {
    const uint32_t start = rgb_render_ctx.cursor;
    const uint32_t end =
        M_MIN(start + (uint32_t)RGB_RENDER_CHUNK_LEDS, (uint32_t)RGB_LED_COUNT);
    render_frame_chunk(start, end);
    rgb_render_ctx.cursor = (uint8_t)end;
    if (end >= RGB_LED_COUNT) {
      rgb_commit_rendered_frame();
    }
    return;
  }

  /* Update RAM-only brownout brightness throttle */
  const uint8_t base_brightness = rgb_base_brightness();
  if (rgb_update_brownout(now_ms, base_brightness)) {
    dirty = true;
  }
  const uint8_t eff_brightness = rgb_effective_brightness(base_brightness);

  /* True < 1 uA hardware shutdown when effective brightness is 0 */
  if (eff_brightness == 0U) {
    pending_chip_sleep = false;
    if (pwr_state != RGB_PWR_HW_OFF) {
      pending_hw_off = true;
      if (!rgb_hw_dma_in_flight()) {
        if (rgb_hw_set_hw_power(false)) {
          memset(prev_frame_buf, 0, sizeof(prev_frame_buf));
          pwr_state = RGB_PWR_HW_OFF;
          pending_hw_off = false;
          dirty = false;
          force_flush = false;
          reactive_was_active = false;
        }
      }
    } else {
      pending_hw_off = false;
      dirty = false;
      force_flush = false;
      reactive_was_active = false;
    }
    return;
  }

  /* Wait non-blockingly for AW20216S 22 ms wake sequence to finish before
   * rendering or queuing any SPI/DMA frame transfer. */
  if (pwr_state == RGB_PWR_WAKING) {
    if (rgb_hw_is_waking())
      return;
    pwr_state = RGB_PWR_ACTIVE;
    dirty = true;
    force_flush = true;
  }

  /* Idle-Zero Reactive Rendering (T3): 0 renders/sec & 0 SPI/sec at idle */
  const bool continuous = has_continuous_anim_layers();
  const bool do_rt = has_rt_depth_layer();
  const bool do_fade = has_fade_layer();
  const bool do_ripple = has_ripple_layer();

  if (!do_fade)
    reactive_fade_active = false;
  if (!do_ripple)
    reactive_ripple_active = false;
  if (!do_fade && !do_ripple)
    reactive_latched_pending = false;

  const bool rt_active = do_rt && matrix_has_active_travel();
  const bool fade_active =
      do_fade && (reactive_fade_active || reactive_latched_pending);
  const bool ripple_active =
      do_ripple && (reactive_ripple_active || reactive_latched_pending);
  const bool reactive_active = rt_active || fade_active || ripple_active;

  /* Complete pending fast chip-sleep transition once zero-frame DMA finishes,
   * unless new visual activity already arrived (avoids redundant OFF->ON). */
  if (pending_chip_sleep) {
    if (dirty || continuous || reactive_active) {
      pending_chip_sleep = false;
    } else if (!rgb_hw_is_busy()) {
      if (rgb_hw_set_chip_enable(false)) {
        pwr_state = RGB_PWR_CHIP_SLEEP;
        pending_chip_sleep = false;
      }
    }
  }

  if (!continuous && !dirty && !reactive_active && !reactive_was_active) {
    return;
  }

  const bool immediate = dirty || (reactive_active && !reactive_was_active);
  if (!immediate && (now_ms - last_frame_ms) < RGB_FRAME_INTERVAL_MS)
    return;
  if (rgb_hw_is_busy())
    return;

  /* Dynamic GCCR + compensated linear PWM brightness (T4):
   * Derive GCCR from gamma-mapped brightness so perceived curve and average LED
   * current match v2.10 exactly across 0..100% while cutting peak pulse current
   * by up to 68% and tripling low-brightness PWM resolution. */
  const uint32_t eff_lin = (uint32_t)rgb_gamma(eff_brightness);
  uint32_t gccr_u32 = (eff_lin * 200U + 127U) / 255U;
  if (gccr_u32 < RGB_GCCR_MIN)
    gccr_u32 = RGB_GCCR_MIN;
  else if (gccr_u32 > RGB_GCCR_MAX)
    gccr_u32 = RGB_GCCR_MAX;
  const uint8_t target_gccr = (uint8_t)gccr_u32;
  const uint32_t pwm_u32 =
      (eff_lin * 200U + (gccr_u32 >> 1U)) / gccr_u32;
  const uint8_t pwm_brightness = (uint8_t)M_MIN(255U, pwm_u32);

  /* Restore hardware power cleanly when transitioning from eff_brightness==0 */
  if (pwr_state == RGB_PWR_HW_OFF) {
    pending_hw_off = false;
    (void)rgb_hw_set_gccr(target_gccr);
    last_applied_gccr = target_gccr;
    if (!rgb_hw_set_hw_power(true)) {
      pwr_state = RGB_PWR_WAKING;
      return;
    }
    pwr_state = RGB_PWR_ACTIVE;
    force_flush = true;
  } else if (target_gccr != last_applied_gccr) {
    if (!rgb_hw_set_gccr(target_gccr))
      return;
    last_applied_gccr = target_gccr;
  }

  last_frame_ms = now_ms;

  /* Advance animation phase strictly on fixed interval so dirty edits never
   * speed up wave or breathing animations (R5) */
  if (continuous && (now_ms - last_anim_ms) >= RGB_FRAME_INTERVAL_MS) {
    anim_phase++;
    last_anim_ms = now_ms;
  }

  if (do_fade || do_ripple) {
    const bool decay_fade = (now_ms - last_fade_ms) >= RGB_FRAME_INTERVAL_MS;
    update_reactive_events(now_ms, do_fade, do_ripple, decay_fade);
    if (decay_fade)
      last_fade_ms = now_ms;
  }

  render_frame_prepare(now_ms, pwm_brightness, do_rt, do_fade, do_ripple);
  const uint32_t first_end =
      M_MIN((uint32_t)RGB_RENDER_CHUNK_LEDS, (uint32_t)RGB_LED_COUNT);
  render_frame_chunk(0U, first_end);
  rgb_render_ctx.cursor = (uint8_t)first_end;
  if (first_end >= RGB_LED_COUNT) {
    rgb_commit_rendered_frame();
  }
}

void rgb_get_state(rgb_global_state_t *out) {
  *out = rgb_state;
}

bool rgb_set_state(const rgb_global_state_t *in) {
  if (in->base_mode > RGB_BASE_PER_KEY || in->base_dir > RGB_DIR_RADIAL)
    return false;
  const bool prev_tachyon = (rgb_state.tachyon_mode != 0U);
  rgb_state = *in;
  rgb_state.brightness_unlock = in->brightness_unlock ? 1U : 0U;
  rgb_state.tachyon_mode = in->tachyon_mode ? 1U : 0U;
  const bool next_tachyon = (rgb_state.tachyon_mode != 0U);
  if (next_tachyon && !prev_tachyon) {
    rgb_clear_reactive_state();
  }
  rgb_sync_fast_caps();
  if (next_tachyon != prev_tachyon) {
    analog_refresh_scan_plan();
  }
  dirty = true;
  rgb_schedule_save();
  return true;
}

bool rgb_get_layer(uint8_t idx, rgb_layer_t *out) {
  if (idx >= RGB_MAX_LAYERS)
    return false;
  *out = rgb_layers[idx];
  return true;
}

bool rgb_set_layer(uint8_t idx, const rgb_layer_t *in) {
  if (idx >= RGB_MAX_LAYERS || in->type > RGB_FX_RT_DEPTH ||
      in->blend > RGB_BLEND_OVERRIDE || in->dir > RGB_DIR_RADIAL)
    return false;
  rgb_layers[idx] = *in;
  rgb_state.preset_id = 0xFFU;
  rgb_sync_fast_caps();
  dirty = true;
  rgb_schedule_save();
  return true;
}

bool rgb_get_per_key(uint8_t offset, uint8_t count, rgb_color_t *out) {
  if (offset >= RGB_LED_COUNT || count == 0U ||
      (uint32_t)offset + (uint32_t)count > RGB_LED_COUNT)
    return false;
  memcpy(out, &per_key_colors[offset], count * sizeof(rgb_color_t));
  return true;
}

bool rgb_set_per_key(uint8_t offset, uint8_t count, const rgb_color_t *in) {
  if (offset >= RGB_LED_COUNT || count == 0U ||
      (uint32_t)offset + (uint32_t)count > RGB_LED_COUNT)
    return false;
  memcpy(&per_key_colors[offset], in, count * sizeof(rgb_color_t));
  rgb_state.preset_id = 0xFFU;
  dirty = true;
  rgb_schedule_save();
  return true;
}

void rgb_get_indicators(rgb_indicators_t *out) {
  *out = rgb_indicators;
}

bool rgb_set_indicators(const rgb_indicators_t *in) {
  if (in == NULL)
    return false;
  rgb_indicators = *in;
  rgb_indicators.flags &= (uint8_t)RGB_IND_VALID_FLAGS_MASK;
  rgb_indicators.reserved = 0U;
  dirty = true;
  rgb_schedule_ind_save();
  return true;
}

#endif
