/*
 * In-spec SPI3 + non-blocking DMA1_CHANNEL2 driver for the Awinic AW20216S
 * 18x12 RGB matrix controller on MADLIONS MAD60 HE V2 Ultra (AT32F405RCT7).
 *
 * Fixes stock HE 1.01 Bug #3: runs SPI3 @ 5.25 MHz (APB1 84 MHz / 16,
 * cleanly below AW20216S 10 MHz max) instead of stock's overclocked 12.25 MHz.
 * Uses DMA1_CHANNEL2 at DMA_PRIORITY_LOW so RGB frames never add jitter to
 * DMA1_CHANNEL1 (8.2 kHz ADC1 Hall-effect scan).
 */
#include "rgb_engine.h"

#if defined(MAD60HE_V2_RGB_ENABLED) && MAD60HE_V2_RGB_ENABLED

#include "at32f402_405.h"
#include "hardware/hardware.h"

#define AW20216S_CMD_PAGE0_WR 0xA0U
#define AW20216S_CMD_PAGE1_WR 0xA2U
#define AW20216S_CMD_PAGE2_WR 0xA4U

#define AW20216S_REG_GCR      0x00U
#define AW20216S_REG_GCCR     0x01U
#define AW20216S_REG_RSTN     0x2FU
#define AW20216S_REG_MIXCR    0x46U

#define AW20216S_VAL_RSTN     0xAEU
#define AW20216S_VAL_GCCR     0xC8U /* 200/255 global current scale */
#define AW20216S_VAL_SL       0xC8U /* 200/255 per-channel scaling */
#define AW20216S_VAL_GCR_ON   0xB1U /* 12 SW lines (SW1..SW12) | CHIPEN=1 */
#define AW20216S_VAL_GCR_OFF  0xB0U /* 12 SW lines (SW1..SW12) | CHIPEN=0 */
#define AW20216S_VAL_MIXCR    0x02U /* LPEN=1 */

#define AW20216S_PWM_COUNT      216U
#define AW20216S_TX_FRAME_LEN   (2U + AW20216S_PWM_COUNT) /* 218 bytes */
#define AW20216S_DMA_TIMEOUT_MS 10U /* 218 B @ 5.25 MHz takes ~0.33 ms */

/* Complete 61-LED physical map verified from stock v1.01 (0x080221A1) + physical
 * hardware check (MAD60 HE V2 Ultra has 1 LED under Spacebar; sister-PCB wing
 * slots 0x23/0xB3 are unpopulated and kept at 0x00). Exact 1:1 key_idx == led_idx! */
const rgb_led_hw_t rgb_led_hw_map[RGB_LED_COUNT] = {
    {0x77U, 0x76U, 0x75U,   0U,  0U,  0U}, /* [ 0] Esc */
    {0x53U, 0x52U, 0x51U,  17U,  0U,  1U}, /* [ 1] 1 */
    {0x2FU, 0x2EU, 0x2DU,  34U,  0U,  2U}, /* [ 2] 2 */
    {0x0BU, 0x0AU, 0x09U,  52U,  0U,  3U}, /* [ 3] 3 */
    {0x1DU, 0x1CU, 0x1BU,  69U,  0U,  4U}, /* [ 4] 4 */
    {0x41U, 0x40U, 0x3FU,  86U,  0U,  5U}, /* [ 5] 5 */
    {0x65U, 0x64U, 0x63U, 103U,  0U,  6U}, /* [ 6] 6 */
    {0x89U, 0x88U, 0x87U, 121U,  0U,  7U}, /* [ 7] 7 */
    {0xADU, 0xACU, 0xABU, 138U,  0U,  8U}, /* [ 8] 8 */
    {0xD1U, 0xD0U, 0xCFU, 155U,  0U,  9U}, /* [ 9] 9 */
    {0xBFU, 0xBEU, 0xBDU, 172U,  0U, 10U}, /* [10] 0 */
    {0x9BU, 0x9AU, 0x99U, 190U,  0U, 11U}, /* [11] - */
    {0x71U, 0x6FU, 0x70U, 207U,  0U, 12U}, /* [12] = */
    {0x17U, 0x15U, 0x16U, 224U,  0U, 13U}, /* [13] Backspace */
    {0x7AU, 0x78U, 0x79U,   0U, 16U, 14U}, /* [14] Tab */
    {0x56U, 0x54U, 0x55U,  17U, 16U, 15U}, /* [15] Q */
    {0x32U, 0x30U, 0x31U,  34U, 16U, 16U}, /* [16] W */
    {0x0EU, 0x0CU, 0x0DU,  52U, 16U, 17U}, /* [17] E */
    {0x20U, 0x1EU, 0x1FU,  69U, 16U, 18U}, /* [18] R */
    {0x44U, 0x42U, 0x43U,  86U, 16U, 19U}, /* [19] T */
    {0x68U, 0x66U, 0x67U, 103U, 16U, 20U}, /* [20] Y */
    {0x8CU, 0x8AU, 0x8BU, 121U, 16U, 21U}, /* [21] U */
    {0xB0U, 0xAEU, 0xAFU, 138U, 16U, 22U}, /* [22] I */
    {0xD4U, 0xD2U, 0xD3U, 155U, 16U, 23U}, /* [23] O */
    {0xC2U, 0xC0U, 0xC1U, 172U, 16U, 24U}, /* [24] P */
    {0x9EU, 0x9CU, 0x9DU, 190U, 16U, 25U}, /* [25] [ */
    {0x4DU, 0x4BU, 0x4CU, 207U, 16U, 26U}, /* [26] ] */
    {0x29U, 0x27U, 0x28U, 224U, 16U, 27U}, /* [27] \ */
    {0x74U, 0x72U, 0x73U,   0U, 32U, 28U}, /* [28] Caps Lock */
    {0x50U, 0x4EU, 0x4FU,  17U, 32U, 29U}, /* [29] A */
    {0x2CU, 0x2AU, 0x2BU,  34U, 32U, 30U}, /* [30] S */
    {0x08U, 0x06U, 0x07U,  52U, 32U, 31U}, /* [31] D */
    {0x1AU, 0x18U, 0x19U,  69U, 32U, 32U}, /* [32] F */
    {0x3EU, 0x3CU, 0x3DU,  86U, 32U, 33U}, /* [33] G */
    {0x62U, 0x60U, 0x61U, 103U, 32U, 34U}, /* [34] H */
    {0x86U, 0x84U, 0x85U, 121U, 32U, 35U}, /* [35] J */
    {0xAAU, 0xA8U, 0xA9U, 138U, 32U, 36U}, /* [36] K */
    {0xCEU, 0xCCU, 0xCDU, 155U, 32U, 37U}, /* [37] L */
    {0xBCU, 0xBAU, 0xBBU, 172U, 32U, 38U}, /* [38] ; */
    {0x98U, 0x96U, 0x97U, 190U, 32U, 39U}, /* [39] ' */
    {0x05U, 0x03U, 0x04U, 224U, 32U, 40U}, /* [40] Enter */
    {0x6EU, 0x6DU, 0x6CU,  17U, 48U, 41U}, /* [41] Left Shift */
    {0x26U, 0x25U, 0x24U,  52U, 48U, 42U}, /* [42] Z */
    {0x02U, 0x01U, 0x00U,  69U, 48U, 43U}, /* [43] X */
    {0x14U, 0x13U, 0x12U,  86U, 48U, 44U}, /* [44] C */
    {0x38U, 0x37U, 0x36U, 103U, 48U, 45U}, /* [45] V */
    {0x5CU, 0x5BU, 0x5AU, 121U, 48U, 46U}, /* [46] B */
    {0x80U, 0x7FU, 0x7EU, 138U, 48U, 47U}, /* [47] N */
    {0xA4U, 0xA3U, 0xA2U, 155U, 48U, 48U}, /* [48] M */
    {0xC8U, 0xC7U, 0xC6U, 172U, 48U, 49U}, /* [49] , */
    {0xB6U, 0xB5U, 0xB4U, 190U, 48U, 50U}, /* [50] . */
    {0x92U, 0x91U, 0x90U, 207U, 48U, 51U}, /* [51] / */
    {0x3BU, 0x39U, 0x3AU, 224U, 48U, 52U}, /* [52] Right Shift */
    {0x7DU, 0x7CU, 0x7BU,   0U, 64U, 53U}, /* [53] Left Ctrl */
    {0x59U, 0x58U, 0x57U,  17U, 64U, 54U}, /* [54] Left Win */
    {0x35U, 0x34U, 0x33U,  34U, 64U, 55U}, /* [55] Left Alt */
    {0x6BU, 0x6AU, 0x69U, 103U, 64U, 56U}, /* [56] Space (single under-switch LED) */
    {0xD7U, 0xD6U, 0xD5U, 155U, 64U, 57U}, /* [57] Right Alt */
    {0xC5U, 0xC4U, 0xC3U, 172U, 64U, 58U}, /* [58] Menu */
    {0xA1U, 0xA0U, 0x9FU, 190U, 64U, 59U}, /* [59] Right Ctrl */
    {0x47U, 0x46U, 0x45U, 207U, 64U, 60U}, /* [60] Fn */
};

typedef enum {
  AW_WAKE_IDLE = 0,
  AW_WAKE_WAIT_EN,   /* EN=HIGH; waiting 2 ms before issuing RSTN */
  AW_WAKE_WAIT_RSTN, /* RSTN written; waiting 20 ms before programming regs */
  AW_WAKE_DMA_SL,    /* Page 2 SL 218 B DMA in flight */
  AW_WAKE_DMA_PWM,   /* Page 1 PWM 218 B DMA in flight */
} aw_wake_state_t;

__attribute__((aligned(4))) static uint8_t tx_buf[AW20216S_TX_FRAME_LEN];
static bool dma_busy = false;
static bool hw_ready = false;
static bool hw_powered = false;
static bool chip_enabled = false;
static uint8_t current_gccr = AW20216S_VAL_GCCR;
static uint32_t dma_start_ms = 0U;
static aw_wake_state_t wake_state = AW_WAKE_IDLE;
static uint32_t wake_ts_ms = 0U;

static inline void aw_cs_low(void) {
  gpio_bits_reset(GPIOC, GPIO_PINS_8);
}

static inline void aw_cs_high(void) {
  gpio_bits_set(GPIOC, GPIO_PINS_8);
}

static void aw_delay_ms(uint32_t ms) {
  const uint32_t start = timer_read();
  while (timer_elapsed(start) < ms) {
#if defined(MAD60HE_V2_SAFE_BOOT)
    board_watchdog_feed();
#endif
  }
}

/* Polling byte transfer used only during 1-time init (~300 us total) */
static void aw_spi_tx_blocking(const uint8_t *data, uint32_t len) {
  aw_cs_low();
  for (uint32_t i = 0; i < len; i++) {
    uint32_t guard = 100000U;
    while (spi_i2s_flag_get(SPI3, SPI_I2S_TDBE_FLAG) == RESET && --guard > 0U)
      ;
    spi_i2s_data_transmit(SPI3, data[i]);
  }
  uint32_t guard = 100000U;
  while (spi_i2s_flag_get(SPI3, SPI_I2S_BF_FLAG) != RESET && --guard > 0U)
    ;
  /* Clear RDBF and ROERR cleanly (AT32 SPI requires reading dt then sts) */
  (void)SPI3->dt;
  (void)SPI3->sts;
  aw_cs_high();
}

static void aw_write_reg(uint8_t page_cmd, uint8_t reg, uint8_t val) {
  const uint8_t pkt[3] = {page_cmd, reg, val};
  aw_spi_tx_blocking(pkt, sizeof(pkt));
}

static void aw_fill_page2_sl_buf(void) {
  /* Page 2: zero all 216 SL channels, then enable ONLY the 61 x 3 = 183
   * populated channels (eliminates sink bias on the 33 unpopulated channels) */
  tx_buf[0] = AW20216S_CMD_PAGE2_WR;
  tx_buf[1] = 0x00U;
  memset(&tx_buf[2], 0x00U, AW20216S_PWM_COUNT);
  for (uint32_t i = 0U; i < RGB_LED_COUNT; i++) {
    const rgb_led_hw_t *m = &rgb_led_hw_map[i];
    tx_buf[2U + m->r_reg] = AW20216S_VAL_SL;
    tx_buf[2U + m->g_reg] = AW20216S_VAL_SL;
    tx_buf[2U + m->b_reg] = AW20216S_VAL_SL;
  }
}

static void aw_fill_page1_zero_buf(void) {
  tx_buf[0] = AW20216S_CMD_PAGE1_WR;
  tx_buf[1] = 0x00U;
  memset(&tx_buf[2], 0x00U, AW20216S_PWM_COUNT);
}

static void aw_start_tx_dma(void) {
  /* Reload only count and buffer address; static channel config lives in init */
  DMA1_CHANNEL2->ctrl_bit.chen = FALSE;
  dma_flag_clear(DMA1_GL2_FLAG);
  DMA1_CHANNEL2->dtcnt = AW20216S_TX_FRAME_LEN;
  DMA1_CHANNEL2->maddr = (uint32_t)(uintptr_t)tx_buf;

  aw_cs_low();
  dma_start_ms = timer_read();
  dma_busy = true;
  spi_i2s_dma_transmitter_enable(SPI3, TRUE);
  DMA1_CHANNEL2->ctrl_bit.chen = TRUE;
}

/* Program AW20216S registers after RSTN settle delay completes (boot-time blocking) */
static void aw_program_post_reset_regs(uint8_t gccr) {
  aw_write_reg(AW20216S_CMD_PAGE0_WR, AW20216S_REG_GCCR, gccr);

  aw_fill_page2_sl_buf();
  aw_spi_tx_blocking(tx_buf, AW20216S_TX_FRAME_LEN);

  aw_fill_page1_zero_buf();
  aw_spi_tx_blocking(tx_buf, AW20216S_TX_FRAME_LEN);

  /* Enable 12 SW scan lines + chip active + low-power idle */
  aw_write_reg(AW20216S_CMD_PAGE0_WR, AW20216S_REG_GCR, AW20216S_VAL_GCR_ON);
  aw_write_reg(AW20216S_CMD_PAGE0_WR, AW20216S_REG_MIXCR, AW20216S_VAL_MIXCR);

  current_gccr = gccr;
}

/* Boot-time blocking AW20216S initialization (runs once before USB/matrix init) */
static void aw_init_chip_regs(uint8_t gccr) {
  aw_delay_ms(2U);

  /* Verified AW20216S initialization sequence (0x0801B8E8) */
  aw_write_reg(AW20216S_CMD_PAGE0_WR, AW20216S_REG_RSTN, AW20216S_VAL_RSTN);
  aw_delay_ms(20U);

  aw_program_post_reset_regs(gccr);
}

/* Advance non-blocking runtime wake state machine using DMA1_CHANNEL2 for the
 * 218 B Page 2 SL and Page 1 PWM transfers (eliminates 678 us blocking stall). */
static void aw_wake_advance(void) {
  if (wake_state == AW_WAKE_WAIT_EN) {
    if (timer_elapsed(wake_ts_ms) >= 2U) {
      aw_write_reg(AW20216S_CMD_PAGE0_WR, AW20216S_REG_RSTN,
                   AW20216S_VAL_RSTN);
      wake_ts_ms = timer_read();
      wake_state = AW_WAKE_WAIT_RSTN;
    }
  } else if (wake_state == AW_WAKE_WAIT_RSTN) {
    if (timer_elapsed(wake_ts_ms) >= 20U && !dma_busy) {
      aw_write_reg(AW20216S_CMD_PAGE0_WR, AW20216S_REG_GCCR, current_gccr);
      aw_fill_page2_sl_buf();
      aw_start_tx_dma();
      wake_state = AW_WAKE_DMA_SL;
    }
  } else if (wake_state == AW_WAKE_DMA_SL) {
    if (!dma_busy) {
      aw_fill_page1_zero_buf();
      aw_start_tx_dma();
      wake_state = AW_WAKE_DMA_PWM;
    }
  } else if (wake_state == AW_WAKE_DMA_PWM) {
    if (!dma_busy) {
      aw_write_reg(AW20216S_CMD_PAGE0_WR, AW20216S_REG_GCR, AW20216S_VAL_GCR_ON);
      aw_write_reg(AW20216S_CMD_PAGE0_WR, AW20216S_REG_MIXCR,
                   AW20216S_VAL_MIXCR);
      wake_state = AW_WAKE_IDLE;
      hw_powered = true;
      chip_enabled = true;
    }
  }
}

void rgb_hw_init(void) {
  crm_periph_clock_enable(CRM_GPIOC_PERIPH_CLOCK, TRUE);
  crm_periph_clock_enable(CRM_SPI3_PERIPH_CLOCK, TRUE);
  crm_periph_clock_enable(CRM_DMA1_PERIPH_CLOCK, TRUE);

  /* PC8 (CS, active-low, idle HIGH) and PC9 (EN, active-high) */
  gpio_init_type gpio;
  gpio_default_para_init(&gpio);
  gpio.gpio_pins = GPIO_PINS_8 | GPIO_PINS_9;
  gpio.gpio_mode = GPIO_MODE_OUTPUT;
  gpio.gpio_out_type = GPIO_OUTPUT_PUSH_PULL;
  gpio.gpio_pull = GPIO_PULL_NONE;
  gpio.gpio_drive_strength = GPIO_DRIVE_STRENGTH_MODERATE;
  gpio_init(GPIOC, &gpio);
  aw_cs_high();
  gpio_bits_set(GPIOC, GPIO_PINS_9); /* EN = HIGH */

  /* PC10 (SCK), PC11 (MISO), PC12 (MOSI) -> AF6 (SPI3) */
  gpio_pin_mux_config(GPIOC, GPIO_PINS_SOURCE10, GPIO_MUX_6);
  gpio_pin_mux_config(GPIOC, GPIO_PINS_SOURCE11, GPIO_MUX_6);
  gpio_pin_mux_config(GPIOC, GPIO_PINS_SOURCE12, GPIO_MUX_6);
  gpio_default_para_init(&gpio);
  gpio.gpio_pins = GPIO_PINS_10 | GPIO_PINS_11 | GPIO_PINS_12;
  gpio.gpio_mode = GPIO_MODE_MUX;
  gpio.gpio_out_type = GPIO_OUTPUT_PUSH_PULL;
  gpio.gpio_pull = GPIO_PULL_NONE;
  gpio.gpio_drive_strength = GPIO_DRIVE_STRENGTH_MODERATE;
  gpio_init(GPIOC, &gpio);

  /* SPI3 Master, Mode 0 (CPOL=0, CPHA=0), 8-bit MSB, SW CS, 84/16 = 5.25 MHz */
  spi_i2s_reset(SPI3);
  spi_init_type spi;
  spi_default_para_init(&spi);
  spi.transmission_mode = SPI_TRANSMIT_FULL_DUPLEX;
  spi.master_slave_mode = SPI_MODE_MASTER;
  spi.mclk_freq_division = SPI_MCLK_DIV_16;
  spi.first_bit_transmission = SPI_FIRST_BIT_MSB;
  spi.frame_bit_num = SPI_FRAME_8BIT;
  spi.clock_polarity = SPI_CLOCK_POLARITY_LOW;
  spi.clock_phase = SPI_CLOCK_PHASE_1EDGE;
  spi.cs_mode_selection = SPI_CS_SOFTWARE_MODE;
  spi_init(SPI3, &spi);
  spi_software_cs_internal_level_set(SPI3, SPI_SWCS_INTERNAL_LEVEL_HIGHT);
  spi_enable(SPI3, TRUE);

  /* Configure DMA1_CHANNEL2 static parameters once (LOW priority, below ADC1
   * DMA1_CHANNEL1 HIGH); per-frame flushes only reload dtcnt and maddr. */
  dma_reset(DMA1_CHANNEL2);
  dma_init_type dma;
  dma_default_para_init(&dma);
  dma.buffer_size = AW20216S_TX_FRAME_LEN;
  dma.direction = DMA_DIR_MEMORY_TO_PERIPHERAL;
  dma.memory_base_addr = (uint32_t)tx_buf;
  dma.memory_data_width = DMA_MEMORY_DATA_WIDTH_BYTE;
  dma.memory_inc_enable = TRUE;
  dma.peripheral_base_addr = (uint32_t)&SPI3->dt;
  dma.peripheral_data_width = DMA_PERIPHERAL_DATA_WIDTH_BYTE;
  dma.peripheral_inc_enable = FALSE;
  dma.priority = DMA_PRIORITY_LOW;
  dma.loop_mode_enable = FALSE;
  dma_init(DMA1_CHANNEL2, &dma);

  dmamux_enable(DMA1, TRUE);
  dmamux_init(DMA1MUX_CHANNEL2, DMAMUX_DMAREQ_ID_SPI3_TX);

  aw_init_chip_regs(AW20216S_VAL_GCCR);

  dma_start_ms = 0U;
  dma_busy = false;
  wake_state = AW_WAKE_IDLE;
  wake_ts_ms = 0U;
  hw_ready = true;
  hw_powered = true;
  chip_enabled = true;
}

void rgb_hw_poll_dma(void) {
  if (dma_busy) {
    const bool done = (dma_flag_get(DMA1_FDT2_FLAG) != RESET) &&
                      (spi_i2s_flag_get(SPI3, SPI_I2S_BF_FLAG) == RESET);
    const bool timed_out =
        (timer_elapsed(dma_start_ms) >= AW20216S_DMA_TIMEOUT_MS);

    if (done || timed_out) {
      dma_flag_clear(DMA1_GL2_FLAG);
      DMA1_CHANNEL2->ctrl_bit.chen = FALSE;
      spi_i2s_dma_transmitter_enable(SPI3, FALSE);
      /* Clear RDBF and ROERR cleanly (AT32 SPI requires reading dt then sts) */
      (void)SPI3->dt;
      (void)SPI3->sts;
      aw_cs_high();
      dma_busy = false;
    }
  }

  if (wake_state != AW_WAKE_IDLE) {
    aw_wake_advance();
  }
}

bool rgb_hw_is_busy(void) {
  rgb_hw_poll_dma();
  return dma_busy || (wake_state != AW_WAKE_IDLE);
}

HMK_RAMFUNC bool rgb_hw_dma_in_flight(void) {
  if (__builtin_expect(!dma_busy && wake_state == AW_WAKE_IDLE, 1)) {
    return false;
  }
  rgb_hw_poll_dma();
  return dma_busy;
}

bool rgb_hw_is_waking(void) {
  rgb_hw_poll_dma();
  return wake_state != AW_WAKE_IDLE;
}

bool rgb_hw_set_gccr(uint8_t gccr) {
  if (!hw_ready)
    return false;
  if (gccr == current_gccr)
    return true;
  if (!hw_powered) {
    current_gccr = gccr;
    return true;
  }
  rgb_hw_poll_dma();
  if (dma_busy)
    return false;
  aw_write_reg(AW20216S_CMD_PAGE0_WR, AW20216S_REG_GCCR, gccr);
  current_gccr = gccr;
  return true;
}

bool rgb_hw_set_chip_enable(bool enable) {
  if (!hw_ready)
    return false;
  if (!hw_powered)
    return !enable;
  if (enable == chip_enabled)
    return true;
  rgb_hw_poll_dma();
  if (dma_busy)
    return false;
  aw_write_reg(AW20216S_CMD_PAGE0_WR, AW20216S_REG_GCR,
               enable ? AW20216S_VAL_GCR_ON : AW20216S_VAL_GCR_OFF);
  chip_enabled = enable;
  return true;
}

bool rgb_hw_set_hw_power(bool enable) {
  if (!hw_ready)
    return false;

  rgb_hw_poll_dma();

  if (!enable) {
    if (!hw_powered && wake_state == AW_WAKE_IDLE)
      return true;
    if (dma_busy)
      return false;
    wake_state = AW_WAKE_IDLE;
    if (hw_powered && chip_enabled) {
      aw_write_reg(AW20216S_CMD_PAGE0_WR, AW20216S_REG_GCR,
                   AW20216S_VAL_GCR_OFF);
    }
    aw_cs_high();
    spi_enable(SPI3, FALSE);
    crm_periph_clock_enable(CRM_SPI3_PERIPH_CLOCK, FALSE);
    gpio_bits_reset(GPIOC, GPIO_PINS_9); /* EN = LOW (< 1 uA shutdown) */
    hw_powered = false;
    chip_enabled = false;
    return true;
  }

  if (hw_powered)
    return true;
  if (dma_busy)
    return false;

  /* Kick off non-blocking 2 ms (EN) + 20 ms (RSTN) + DMA wake state machine so
   * USB, HID, and Hall scanning experience 0 ms stall on brightness 0 -> >0 or
   * USB resume. Caller waits until rgb_hw_is_waking() clears before flushing. */
  if (wake_state == AW_WAKE_IDLE) {
    aw_cs_high();
    gpio_bits_set(GPIOC, GPIO_PINS_9); /* EN = HIGH */
    crm_periph_clock_enable(CRM_SPI3_PERIPH_CLOCK, TRUE);
    spi_enable(SPI3, TRUE);
    wake_ts_ms = timer_read();
    wake_state = AW_WAKE_WAIT_EN;
  }
  return false;
}

bool rgb_hw_flush(const rgb_color_t frame[RGB_LED_COUNT]) {
  if (!hw_ready || !hw_powered || wake_state != AW_WAKE_IDLE)
    return false;
  rgb_hw_poll_dma();
  if (dma_busy)
    return false;

  tx_buf[0] = AW20216S_CMD_PAGE1_WR;
  tx_buf[1] = 0x00U;
  memset(&tx_buf[2], 0x00U, AW20216S_PWM_COUNT);

  for (uint32_t i = 0; i < RGB_LED_COUNT; i++) {
    const rgb_led_hw_t *m = &rgb_led_hw_map[i];
    tx_buf[2U + m->r_reg] = frame[i].r;
    tx_buf[2U + m->g_reg] = frame[i].g;
    tx_buf[2U + m->b_reg] = frame[i].b;
  }

  aw_start_tx_dma();
  return true;
}

#endif
