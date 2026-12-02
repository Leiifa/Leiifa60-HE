/**
 * @file mad60he_v2_hw_map.h
 * @brief Verified hardware pinout, AW20216S RGB matrix map, and NMUX1308PW Hall/ADC1
 *        wiring tables for the MADLIONS MAD60 HE V2 Ultra (Artery AT32F405xC).
 *
 * Auto-generated directly from stock firmware v1.01 (app_0x08010000.bin,
 * SHA-256: c669372312be6ebb2d1f3fd27292e123a4683d4e5f6470582f3c295cf6430d2d) by extract_blueprint.py.
 * Ready for libhmk / QMK / bare-metal AT32F405xx custom firmware (Phase 7 & 8).
 */

#ifndef MAD60HE_V2_HW_MAP_H
#define MAD60HE_V2_HW_MAP_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* ===========================================================================
 * 1. MCU & Clock Tree (Artery AT32F405xC, 256 KB Flash, 96 KB SRAM)
 * ========================================================================= */
#define MAD60_HEXT_HZ                12000000UL
#define MAD60_SCLK_HZ                196000000UL  /* PLL: 12MHz / 3 * 196 / 4 */
#define MAD60_HCLK_HZ                196000000UL  /* AHBDIV = /1 */
#define MAD60_PCLK1_HZ               98000000UL   /* APB1DIV = /2 */
#define MAD60_PCLK2_HZ               196000000UL  /* APB2DIV = /1 */
#define MAD60_TMR2_CLK_HZ            196000000UL  /* 2 x PCLK1 */

/* Stock firmware writes ADCCOM->CCTRL = 0x00020000 (ADC_DIV_4 -> 49 MHz, OVERCLOCKED!).
 * Custom firmware MUST use ADC_DIV_7 (0x05 << 16) for exact 28.0 MHz (datasheet max). */
#define MAD60_ADCCOM_CCTRL_STOCK     0x00020000UL /* ADC_DIV_4 = 49.0 MHz (overclocked) */
#define MAD60_ADCCOM_CCTRL_28MHZ     0x00050000UL /* ADC_DIV_7 = 28.0 MHz (in-spec max) */

/* ===========================================================================
 * 2. Matrix & Flash Partition Geometry
 * ========================================================================= */
#define MAD60_MATRIX_ROWS            5U
#define MAD60_MATRIX_COLS            14U
#define MAD60_MATRIX_SLOTS           70U
#define MAD60_PHYSICAL_KEYS          61U
#define MAD60_NO_KEY                 0xFFU

#define MAD60_FLASH_BOOT_ADDR        0x08000000UL /* 32 KB DuckBread IAP */
#define MAD60_FLASH_EF_ADDR          0x08008000UL /* 32 KB EasyFlash ENV */
#define MAD60_FLASH_APP_ADDR         0x08010000UL /* 176 KB App slot */
#define MAD60_FLASH_EEPROM_ADDR      0x0803C000UL /* 16 KB QMK WL EEPROM */
#define MAD60_BOOT_MAGIC_RAM_ADDR    0x20017FFCUL /* Top of 96 KB SRAM */
#define MAD60_BOOT_MAGIC_VALUE       0x96969696UL

/* ===========================================================================
 * 3. AW20216S RGB Matrix Controller (SPI3 on PC10/PC11/PC12, CS=PC8, EN=PC9)
 * ========================================================================= */
#define MAD60_RGB_LED_COUNT          63U  /* 61 key LEDs + 2 Spacebar flanking LEDs (56, 58) */
#define MAD60_AW20216S_CHANNELS      216U /* 18 CS x 12 SW */
#define MAD60_AW20216S_SPI_AF        6U   /* AF6 = SPI3 on PC10/PC11/PC12 */
#define MAD60_AW20216S_CS_PORT_IDX   2U   /* GPIOC */
#define MAD60_AW20216S_CS_PIN        8U   /* PC8, active-low */
#define MAD60_AW20216S_EN_PORT_IDX   2U   /* GPIOC */
#define MAD60_AW20216S_EN_PIN        9U   /* PC9, active-high */
#define MAD60_AW20216S_SCK_PIN       10U  /* PC10 */
#define MAD60_AW20216S_MISO_PIN      11U  /* PC11 */
#define MAD60_AW20216S_MOSI_PIN      12U  /* PC12 */
#define MAD60_AW20216S_DMAMUX_RX     14U  /* SPI3_RX */
#define MAD60_AW20216S_DMAMUX_TX     15U  /* SPI3_TX */

/* SPI3 protocol command bytes: 0xA0 | (page << 1) | rw (Mode 0, MSB-first, 8-bit) */
#define AW20216S_CMD_PAGE0_FUNC_WR   0xA0U
#define AW20216S_CMD_PAGE1_PWM_WR    0xA2U
#define AW20216S_CMD_PAGE2_SCALE_WR  0xA4U

/* AW20216S init register values verified from 0x0801B8E8..0x0801B994 */
#define AW20216S_REG_GCR             0x00U /* Page 0 */
#define AW20216S_REG_GCCR            0x01U /* Page 0 */
#define AW20216S_REG_RSTN            0x2FU /* Page 0 */
#define AW20216S_REG_MIXCR           0x46U /* Page 0 */
#define AW20216S_VAL_RSTN_RESET      0xAEU
#define AW20216S_VAL_GCCR_STOCK      0xC8U /* 200 / 255 (78.4%) */
#define AW20216S_VAL_SL_STOCK        0xC8U /* All 216 SL regs = 200 / 255 */
#define AW20216S_VAL_GCR_STOCK       0xB1U /* SWSEL=11 (12 SW lines) | CHIPEN=1 */
#define AW20216S_VAL_MIXCR_STOCK     0x02U /* LPEN=1 */

/* LED_FLAG_* bitmask (QMK compatible) */
#define MAD60_LED_FLAG_MODIFIER      0x01U
#define MAD60_LED_FLAG_KEYLIGHT      0x04U

/* Spacebar auxiliary LEDs (not bound in matrix_co) */
#define MAD60_LED_SPACE_LEFT_WING    56U
#define MAD60_LED_SPACE_CENTER       57U
#define MAD60_LED_SPACE_RIGHT_WING   58U

typedef struct {
    uint8_t driver; /* Always 0 (single AW20216S) */
    uint8_t r;      /* Page 1 PWM register offset (0..215) = (sw-1)*18 + (cs-1) */
    uint8_t g;      /* Page 1 PWM register offset (0..215) */
    uint8_t b;      /* Page 1 PWM register offset (0..215) */
    uint8_t x;      /* Physical X coordinate (0..224) */
    uint8_t y;      /* Physical Y coordinate (0..64) */
    uint8_t flags;  /* QMK LED_FLAG_* bitmask */
    uint8_t row;    /* Matrix row 0..4, or MAD60_NO_KEY (0xFF) for LEDs 56 & 58 */
    uint8_t col;    /* Matrix col 0..13, or MAD60_NO_KEY (0xFF) for LEDs 56 & 58 */
} mad60_led_t;

/* Complete 63-LED hardware map (g_aw20216s_leds @ 0x080221A1 + g_led_config @ 0x080230D8) */
static const mad60_led_t MAD60_LEDS[MAD60_RGB_LED_COUNT] = {
    { 0U, 0x77U, 0x76U, 0x75U,   0U,  0U, 0x04U,    0U,    0U }, /* [ 0] Esc                    SW7  R=CS12 G=CS11 B=CS10 */
    { 0U, 0x53U, 0x52U, 0x51U,  17U,  0U, 0x04U,    0U,    1U }, /* [ 1] 1                      SW5  R=CS12 G=CS11 B=CS10 */
    { 0U, 0x2FU, 0x2EU, 0x2DU,  34U,  0U, 0x04U,    0U,    2U }, /* [ 2] 2                      SW3  R=CS12 G=CS11 B=CS10 */
    { 0U, 0x0BU, 0x0AU, 0x09U,  52U,  0U, 0x04U,    0U,    3U }, /* [ 3] 3                      SW1  R=CS12 G=CS11 B=CS10 */
    { 0U, 0x1DU, 0x1CU, 0x1BU,  69U,  0U, 0x04U,    0U,    4U }, /* [ 4] 4                      SW2  R=CS12 G=CS11 B=CS10 */
    { 0U, 0x41U, 0x40U, 0x3FU,  86U,  0U, 0x04U,    0U,    5U }, /* [ 5] 5                      SW4  R=CS12 G=CS11 B=CS10 */
    { 0U, 0x65U, 0x64U, 0x63U, 103U,  0U, 0x04U,    0U,    6U }, /* [ 6] 6                      SW6  R=CS12 G=CS11 B=CS10 */
    { 0U, 0x89U, 0x88U, 0x87U, 121U,  0U, 0x04U,    0U,    7U }, /* [ 7] 7                      SW8  R=CS12 G=CS11 B=CS10 */
    { 0U, 0xADU, 0xACU, 0xABU, 138U,  0U, 0x04U,    0U,    8U }, /* [ 8] 8                      SW10 R=CS12 G=CS11 B=CS10 */
    { 0U, 0xD1U, 0xD0U, 0xCFU, 155U,  0U, 0x04U,    0U,    9U }, /* [ 9] 9                      SW12 R=CS12 G=CS11 B=CS10 */
    { 0U, 0xBFU, 0xBEU, 0xBDU, 172U,  0U, 0x04U,    0U,   10U }, /* [10] 0                      SW11 R=CS12 G=CS11 B=CS10 */
    { 0U, 0x9BU, 0x9AU, 0x99U, 190U,  0U, 0x04U,    0U,   11U }, /* [11] -                      SW9  R=CS12 G=CS11 B=CS10 */
    { 0U, 0x71U, 0x6FU, 0x70U, 207U,  0U, 0x04U,    0U,   12U }, /* [12] =                      SW7  R=CS6  G=CS4  B=CS5  */
    { 0U, 0x17U, 0x15U, 0x16U, 224U,  0U, 0x05U,    0U,   13U }, /* [13] Backspace              SW2  R=CS6  G=CS4  B=CS5  */
    { 0U, 0x7AU, 0x78U, 0x79U,   0U, 16U, 0x05U,    1U,    0U }, /* [14] Tab                    SW7  R=CS15 G=CS13 B=CS14 */
    { 0U, 0x56U, 0x54U, 0x55U,  17U, 16U, 0x04U,    1U,    1U }, /* [15] Q                      SW5  R=CS15 G=CS13 B=CS14 */
    { 0U, 0x32U, 0x30U, 0x31U,  34U, 16U, 0x04U,    1U,    2U }, /* [16] W                      SW3  R=CS15 G=CS13 B=CS14 */
    { 0U, 0x0EU, 0x0CU, 0x0DU,  52U, 16U, 0x04U,    1U,    3U }, /* [17] E                      SW1  R=CS15 G=CS13 B=CS14 */
    { 0U, 0x20U, 0x1EU, 0x1FU,  69U, 16U, 0x04U,    1U,    4U }, /* [18] R                      SW2  R=CS15 G=CS13 B=CS14 */
    { 0U, 0x44U, 0x42U, 0x43U,  86U, 16U, 0x04U,    1U,    5U }, /* [19] T                      SW4  R=CS15 G=CS13 B=CS14 */
    { 0U, 0x68U, 0x66U, 0x67U, 103U, 16U, 0x04U,    1U,    6U }, /* [20] Y                      SW6  R=CS15 G=CS13 B=CS14 */
    { 0U, 0x8CU, 0x8AU, 0x8BU, 121U, 16U, 0x04U,    1U,    7U }, /* [21] U                      SW8  R=CS15 G=CS13 B=CS14 */
    { 0U, 0xB0U, 0xAEU, 0xAFU, 138U, 16U, 0x04U,    1U,    8U }, /* [22] I                      SW10 R=CS15 G=CS13 B=CS14 */
    { 0U, 0xD4U, 0xD2U, 0xD3U, 155U, 16U, 0x04U,    1U,    9U }, /* [23] O                      SW12 R=CS15 G=CS13 B=CS14 */
    { 0U, 0xC2U, 0xC0U, 0xC1U, 172U, 16U, 0x04U,    1U,   10U }, /* [24] P                      SW11 R=CS15 G=CS13 B=CS14 */
    { 0U, 0x9EU, 0x9CU, 0x9DU, 190U, 16U, 0x04U,    1U,   11U }, /* [25] [                      SW9  R=CS15 G=CS13 B=CS14 */
    { 0U, 0x4DU, 0x4BU, 0x4CU, 207U, 16U, 0x04U,    1U,   12U }, /* [26] ]                      SW5  R=CS6  G=CS4  B=CS5  */
    { 0U, 0x29U, 0x27U, 0x28U, 224U, 16U, 0x04U,    1U,   13U }, /* [27] \                      SW3  R=CS6  G=CS4  B=CS5  */
    { 0U, 0x74U, 0x72U, 0x73U,   0U, 32U, 0x05U,    2U,    0U }, /* [28] Caps Lock              SW7  R=CS9  G=CS7  B=CS8  */
    { 0U, 0x50U, 0x4EU, 0x4FU,  17U, 32U, 0x04U,    2U,    1U }, /* [29] A                      SW5  R=CS9  G=CS7  B=CS8  */
    { 0U, 0x2CU, 0x2AU, 0x2BU,  34U, 32U, 0x04U,    2U,    2U }, /* [30] S                      SW3  R=CS9  G=CS7  B=CS8  */
    { 0U, 0x08U, 0x06U, 0x07U,  52U, 32U, 0x04U,    2U,    3U }, /* [31] D                      SW1  R=CS9  G=CS7  B=CS8  */
    { 0U, 0x1AU, 0x18U, 0x19U,  69U, 32U, 0x04U,    2U,    4U }, /* [32] F                      SW2  R=CS9  G=CS7  B=CS8  */
    { 0U, 0x3EU, 0x3CU, 0x3DU,  86U, 32U, 0x04U,    2U,    5U }, /* [33] G                      SW4  R=CS9  G=CS7  B=CS8  */
    { 0U, 0x62U, 0x60U, 0x61U, 103U, 32U, 0x04U,    2U,    6U }, /* [34] H                      SW6  R=CS9  G=CS7  B=CS8  */
    { 0U, 0x86U, 0x84U, 0x85U, 121U, 32U, 0x04U,    2U,    7U }, /* [35] J                      SW8  R=CS9  G=CS7  B=CS8  */
    { 0U, 0xAAU, 0xA8U, 0xA9U, 138U, 32U, 0x04U,    2U,    8U }, /* [36] K                      SW10 R=CS9  G=CS7  B=CS8  */
    { 0U, 0xCEU, 0xCCU, 0xCDU, 155U, 32U, 0x04U,    2U,    9U }, /* [37] L                      SW12 R=CS9  G=CS7  B=CS8  */
    { 0U, 0xBCU, 0xBAU, 0xBBU, 172U, 32U, 0x04U,    2U,   10U }, /* [38] ;                      SW11 R=CS9  G=CS7  B=CS8  */
    { 0U, 0x98U, 0x96U, 0x97U, 190U, 32U, 0x04U,    2U,   11U }, /* [39] '                      SW9  R=CS9  G=CS7  B=CS8  */
    { 0U, 0x05U, 0x03U, 0x04U, 224U, 32U, 0x05U,    2U,   13U }, /* [40] Enter                  SW1  R=CS6  G=CS4  B=CS5  */
    { 0U, 0x6EU, 0x6DU, 0x6CU,  17U, 48U, 0x05U,    3U,    1U }, /* [41] Left Shift             SW7  R=CS3  G=CS2  B=CS1  */
    { 0U, 0x26U, 0x25U, 0x24U,  52U, 48U, 0x04U,    3U,    3U }, /* [42] Z                      SW3  R=CS3  G=CS2  B=CS1  */
    { 0U, 0x02U, 0x01U, 0x00U,  69U, 48U, 0x04U,    3U,    4U }, /* [43] X                      SW1  R=CS3  G=CS2  B=CS1  */
    { 0U, 0x14U, 0x13U, 0x12U,  86U, 48U, 0x04U,    3U,    5U }, /* [44] C                      SW2  R=CS3  G=CS2  B=CS1  */
    { 0U, 0x38U, 0x37U, 0x36U, 103U, 48U, 0x04U,    3U,    6U }, /* [45] V                      SW4  R=CS3  G=CS2  B=CS1  */
    { 0U, 0x5CU, 0x5BU, 0x5AU, 121U, 48U, 0x04U,    3U,    7U }, /* [46] B                      SW6  R=CS3  G=CS2  B=CS1  */
    { 0U, 0x80U, 0x7FU, 0x7EU, 138U, 48U, 0x04U,    3U,    8U }, /* [47] N                      SW8  R=CS3  G=CS2  B=CS1  */
    { 0U, 0xA4U, 0xA3U, 0xA2U, 155U, 48U, 0x04U,    3U,    9U }, /* [48] M                      SW10 R=CS3  G=CS2  B=CS1  */
    { 0U, 0xC8U, 0xC7U, 0xC6U, 172U, 48U, 0x04U,    3U,   10U }, /* [49] ,                      SW12 R=CS3  G=CS2  B=CS1  */
    { 0U, 0xB6U, 0xB5U, 0xB4U, 190U, 48U, 0x04U,    3U,   11U }, /* [50] .                      SW11 R=CS3  G=CS2  B=CS1  */
    { 0U, 0x92U, 0x91U, 0x90U, 207U, 48U, 0x04U,    3U,   12U }, /* [51] /                      SW9  R=CS3  G=CS2  B=CS1  */
    { 0U, 0x3BU, 0x39U, 0x3AU, 224U, 48U, 0x05U,    3U,   13U }, /* [52] Right Shift            SW4  R=CS6  G=CS4  B=CS5  */
    { 0U, 0x7DU, 0x7CU, 0x7BU,   0U, 64U, 0x05U,    4U,    0U }, /* [53] Left Ctrl              SW7  R=CS18 G=CS17 B=CS16 */
    { 0U, 0x59U, 0x58U, 0x57U,  17U, 64U, 0x05U,    4U,    1U }, /* [54] Left Win               SW5  R=CS18 G=CS17 B=CS16 */
    { 0U, 0x35U, 0x34U, 0x33U,  34U, 64U, 0x05U,    4U,    2U }, /* [55] Left Alt               SW3  R=CS18 G=CS17 B=CS16 */
    { 0U, 0x23U, 0x22U, 0x21U,  69U, 64U, 0x04U, 0xFFU, 0xFFU }, /* [56] Space (Left Wing LED)  SW2  R=CS18 G=CS17 B=CS16 */
    { 0U, 0x6BU, 0x6AU, 0x69U, 103U, 64U, 0x04U,    4U,    6U }, /* [57] Space                  SW6  R=CS18 G=CS17 B=CS16 */
    { 0U, 0xB3U, 0xB2U, 0xB1U, 130U, 64U, 0x04U, 0xFFU, 0xFFU }, /* [58] Space (Right Wing LED) SW10 R=CS18 G=CS17 B=CS16 */
    { 0U, 0xD7U, 0xD6U, 0xD5U, 155U, 64U, 0x05U,    4U,    9U }, /* [59] Right Alt              SW12 R=CS18 G=CS17 B=CS16 */
    { 0U, 0xC5U, 0xC4U, 0xC3U, 172U, 64U, 0x05U,    4U,   10U }, /* [60] Menu                   SW11 R=CS18 G=CS17 B=CS16 */
    { 0U, 0xA1U, 0xA0U, 0x9FU, 190U, 64U, 0x05U,    4U,   11U }, /* [61] Right Ctrl             SW9  R=CS18 G=CS17 B=CS16 */
    { 0U, 0x47U, 0x46U, 0x45U, 207U, 64U, 0x05U,    4U,   12U }, /* [62] Fn                     SW4  R=CS18 G=CS17 B=CS16 */
};

/* Matrix (row, col) -> LED index (0..62), or MAD60_NO_KEY (0xFF) */
static const uint8_t MAD60_MATRIX_TO_LED[MAD60_MATRIX_ROWS][MAD60_MATRIX_COLS] = {
    {    0U,    1U,    2U,    3U,    4U,    5U,    6U,    7U,    8U,    9U,   10U,   11U,   12U,   13U }, /* Row 0 */
    {   14U,   15U,   16U,   17U,   18U,   19U,   20U,   21U,   22U,   23U,   24U,   25U,   26U,   27U }, /* Row 1 */
    {   28U,   29U,   30U,   31U,   32U,   33U,   34U,   35U,   36U,   37U,   38U,   39U, 0xFFU,   40U }, /* Row 2 */
    { 0xFFU,   41U, 0xFFU,   42U,   43U,   44U,   45U,   46U,   47U,   48U,   49U,   50U,   51U,   52U }, /* Row 3 */
    {   53U,   54U,   55U, 0xFFU, 0xFFU, 0xFFU,   57U, 0xFFU, 0xFFU,   59U,   60U,   61U,   62U, 0xFFU }, /* Row 4 */
};

/* ===========================================================================
 * 4. NMUX1308PW Hall-Effect Analog Multiplexers & ADC1 Wiring
 * ========================================================================= */
#define MAD60_HALL_MUX_COUNT         9U   /* 9x NMUX1308PW 8:1 analog muxes */
#define MAD60_HALL_MUX_STATES        8U   /* PB5:PB4:PB3 = 0..7 */
#define MAD60_ADC_TOTAL_CHANNELS     12U  /* 3 rail monitors + 9 Hall mux outputs */
#define MAD60_ADC_HALL_DMA_OFFSET    3U   /* Hall channels occupy DMA slots 3..11 */
#define MAD60_ADC1_DMAMUX_REQ        5U   /* DMAMUX request ID for ADC1 */

/* Shared 3-bit mux select lines on GPIOB (active-high binary 0..7) */
#define MAD60_MUX_GPIO_BASE          0x40020400UL /* GPIOB */
#define MAD60_MUX_S0_PIN             3U   /* PB3 (bit 0, mask 0x0008) */
#define MAD60_MUX_S1_PIN             4U   /* PB4 (bit 1, mask 0x0010) */
#define MAD60_MUX_S2_PIN             5U   /* PB5 (bit 2, mask 0x0020) */
#define MAD60_MUX_PIN_MASK           0x0038U
/* Atomic GPIOB->SCR value to switch to mux state s (0..7) in 1 bus write:
 * upper 16 bits clear (~s & 7) << 3, lower 16 bits set (s & 7) << 3 */
#define MAD60_MUX_GPIOB_SCR(s)       ((((uint32_t)(~(s) & 7U) << 3U) << 16U) | ((uint32_t)((s) & 7U) << 3U))

/* ADC1 regular sequence (OSQ3 -> OSQ2, 12 channels total) */
#define MAD60_ADC_CH_RAIL_VREFINT    17U  /* DMA slot 0: internal ~1.20V bandgap */
#define MAD60_ADC_CH_RAIL_PB0        8U   /* DMA slot 1: PB0 power rail divider */
#define MAD60_ADC_CH_RAIL_PA4        4U   /* DMA slot 2: PA4 power rail divider */

/* Stock rail brownout guard thresholds (12-bit ADC counts, 0x08012FFE..0x08013056) */
#define MAD60_RAIL_VREFINT_MIN       1360U /* VDDA <= ~3.61 V */
#define MAD60_RAIL_VREFINT_MAX       1550U /* VDDA >= ~3.17 V */
#define MAD60_RAIL_PB0_MIN           2300U /* >= ~1.85 V at PB0 */
#define MAD60_RAIL_PA4_MIN           2400U /* >= ~1.93 V at PA4 */

/* Stock ADC1 register values (0x0802308C) */
#define MAD60_ADC1_CTRL1_STOCK       0x00000100UL /* SQEN=1 */
#define MAD60_ADC1_CTRL2_STOCK       0x00940101UL /* ITSRVEN|OCTEN|TMR2_TRGOUT|OCDMAEN|ADCEN */
#define MAD60_ADC1_OSQ1_12CH         0x00B00000UL /* OCLEN = 11 (12 channels) */
#define MAD60_ADC1_OSQ2_12CH         0x0E628C41UL /* ranks 7..12: IN1,2,3,5,6,7 */
#define MAD60_ADC1_OSQ3_12CH         0x00F49111UL /* ranks 1..6:  IN17,8,4,9,15,0 */
/* 9-channel Hall-only sequence for Phase 7 Tachyon 8 kHz mode (decimate rails separately) */
#define MAD60_ADC1_OSQ1_9CH_HALL     0x00800000UL /* OCLEN = 8 (9 channels) */
#define MAD60_ADC1_OSQ2_9CH_HALL     0x00001CC5UL /* ranks 7..9: IN5,6,7 */
#define MAD60_ADC1_OSQ3_9CH_HALL     0x062081E9UL /* ranks 1..6: IN9,15,0,1,2,3 */
#define MAD60_ADC1_SPT_ALL_55P5_1    0x00B6DB6DUL /* Stock: 55.5 cyc (code 5) */
#define MAD60_ADC1_SPT_ALL_55P5_2    0x2DB6DB6DUL
#define MAD60_ADC1_SPT_ALL_13P5_1    0x00492492UL /* 8 kHz Tachyon: 13.5 cyc (code 2) */
#define MAD60_ADC1_SPT_ALL_13P5_2    0x12492492UL
#define MAD60_ADC1_SPT_ALL_7P5_1     0x00249249UL /* 8 kHz Tachyon fast: 7.5 cyc (code 1) */
#define MAD60_ADC1_SPT_ALL_7P5_2     0x09249249UL

/* TMR2 timing presets (TMR2_CLK = 196 MHz, CTRL2 = 0x0020 TRGOUT=Update) */
#define MAD60_TMR2_PSC_STOCK_4KHZ    611U   /* 196MHz / (612*10) = 32,026.14 Hz -> 4,003.27 Hz */
#define MAD60_TMR2_ARR_STOCK_4KHZ    9U
#define MAD60_TMR2_PSC_TACHYON_8KHZ  0U     /* 196MHz / 3062 = 64,010.45 Hz -> 8,001.31 Hz */
#define MAD60_TMR2_ARR_TACHYON_8KHZ  3061U

/* 9 Hall ADC channels ordered by mux_ic_index 0..8 (matches DMA slots 3..11) */
static const uint8_t MAD60_HALL_ADC_CHANNELS[MAD60_HALL_MUX_COUNT] = {
     9U /* PB1 */, 15U /* PC5 */,  0U /* PA0 */,  1U /* PA1 */,  2U /* PA2 */,  3U /* PA3 */,  5U /* PA5 */,  6U /* PA6 */,  7U /* PA7 */
};

typedef struct {
    uint8_t row; /* 0..4, or MAD60_NO_KEY (0xFF) if unused */
    uint8_t col; /* 0..13, or MAD60_NO_KEY (0xFF) if unused */
} mad60_rc_t;

/* 8 mux states x 9 ADC lines -> matrix (row, col), verbatim from 0x080219F4 */
static const mad60_rc_t MAD60_HALL_MUX_MAP[MAD60_HALL_MUX_STATES][MAD60_HALL_MUX_COUNT] = {
    /* mux 0 (PB5:PB3 = 000) */
    { { 0xFFU, 0xFFU }, {    2U,    1U }, {    2U,    3U }, {    2U,    5U }, { 0xFFU, 0xFFU }, {    2U,    8U }, {    2U,   10U }, {    3U,   12U }, {    4U,   11U } },
    /* mux 1 (PB5:PB3 = 001) */
    { {    0U,    0U }, {    1U,    1U }, {    1U,    3U }, {    1U,    5U }, {    0U,    7U }, {    1U,    8U }, {    1U,   10U }, { 0xFFU, 0xFFU }, {    4U,   12U } },
    /* mux 2 (PB5:PB3 = 010) */
    { {    1U,    0U }, {    0U,    1U }, {    0U,    3U }, {    0U,    5U }, {    1U,    7U }, {    0U,    8U }, {    0U,   10U }, { 0xFFU, 0xFFU }, { 0xFFU, 0xFFU } },
    /* mux 3 (PB5:PB3 = 011) */
    { {    2U,    0U }, {    4U,    2U }, {    3U,    4U }, {    3U,    6U }, {    4U,    6U }, {    3U,    9U }, {    3U,   11U }, {    4U,   10U }, {    3U,   13U } },
    /* mux 4 (PB5:PB3 = 100) */
    { {    3U,    1U }, {    1U,    2U }, {    1U,    4U }, {    1U,    6U }, { 0xFFU, 0xFFU }, {    1U,    9U }, {    1U,   11U }, {    1U,   12U }, { 0xFFU, 0xFFU } },
    /* mux 5 (PB5:PB3 = 101) */
    { { 0xFFU, 0xFFU }, {    2U,    2U }, {    2U,    4U }, {    2U,    6U }, {    3U,    8U }, {    2U,    9U }, {    4U,    9U }, { 0xFFU, 0xFFU }, {    2U,   13U } },
    /* mux 6 (PB5:PB3 = 110) */
    { {    4U,    0U }, {    0U,    2U }, {    0U,    4U }, {    0U,    6U }, { 0xFFU, 0xFFU }, {    0U,    9U }, {    0U,   11U }, {    0U,   12U }, {    1U,   13U } },
    /* mux 7 (PB5:PB3 = 111) */
    { {    4U,    1U }, {    3U,    3U }, {    3U,    5U }, {    3U,    7U }, {    2U,    7U }, {    3U,   10U }, {    2U,   11U }, { 0xFFU, 0xFFU }, {    0U,   13U } },
};

typedef struct {
    uint8_t mux_ic;      /* 0..8 (index into MAD60_HALL_ADC_CHANNELS), or 0xFF */
    uint8_t adc_channel; /* AT32F405 ADC1_INx, or 0xFF */
    uint8_t mux_state;   /* 0..7 (PB5:PB4:PB3), or 0xFF */
    uint8_t dma_slot;    /* 3..11 in stock 12-ch DMA buffer, or 0xFF */
} mad60_hall_loc_t;

/* Reverse lookup: matrix (row, col) -> (mux_ic, adc_channel, mux_state, dma_slot) */
static const mad60_hall_loc_t MAD60_MATRIX_TO_HALL[MAD60_MATRIX_ROWS][MAD60_MATRIX_COLS] = {
    { /* Row 0 */
        {  0U,  9U,  1U,  3U }, /* (0, 0) Esc          PB1 (IN9 ) mux=1 */
        {  1U, 15U,  2U,  4U }, /* (0, 1) 1            PC5 (IN15) mux=2 */
        {  1U, 15U,  6U,  4U }, /* (0, 2) 2            PC5 (IN15) mux=6 */
        {  2U,  0U,  2U,  5U }, /* (0, 3) 3            PA0 (IN0 ) mux=2 */
        {  2U,  0U,  6U,  5U }, /* (0, 4) 4            PA0 (IN0 ) mux=6 */
        {  3U,  1U,  2U,  6U }, /* (0, 5) 5            PA1 (IN1 ) mux=2 */
        {  3U,  1U,  6U,  6U }, /* (0, 6) 6            PA1 (IN1 ) mux=6 */
        {  4U,  2U,  1U,  7U }, /* (0, 7) 7            PA2 (IN2 ) mux=1 */
        {  5U,  3U,  2U,  8U }, /* (0, 8) 8            PA3 (IN3 ) mux=2 */
        {  5U,  3U,  6U,  8U }, /* (0, 9) 9            PA3 (IN3 ) mux=6 */
        {  6U,  5U,  2U,  9U }, /* (0,10) 0            PA5 (IN5 ) mux=2 */
        {  6U,  5U,  6U,  9U }, /* (0,11) -            PA5 (IN5 ) mux=6 */
        {  7U,  6U,  6U, 10U }, /* (0,12) =            PA6 (IN6 ) mux=6 */
        {  8U,  7U,  7U, 11U }, /* (0,13) Backspace    PA7 (IN7 ) mux=7 */
    },
    { /* Row 1 */
        {  0U,  9U,  2U,  3U }, /* (1, 0) Tab          PB1 (IN9 ) mux=2 */
        {  1U, 15U,  1U,  4U }, /* (1, 1) Q            PC5 (IN15) mux=1 */
        {  1U, 15U,  4U,  4U }, /* (1, 2) W            PC5 (IN15) mux=4 */
        {  2U,  0U,  1U,  5U }, /* (1, 3) E            PA0 (IN0 ) mux=1 */
        {  2U,  0U,  4U,  5U }, /* (1, 4) R            PA0 (IN0 ) mux=4 */
        {  3U,  1U,  1U,  6U }, /* (1, 5) T            PA1 (IN1 ) mux=1 */
        {  3U,  1U,  4U,  6U }, /* (1, 6) Y            PA1 (IN1 ) mux=4 */
        {  4U,  2U,  2U,  7U }, /* (1, 7) U            PA2 (IN2 ) mux=2 */
        {  5U,  3U,  1U,  8U }, /* (1, 8) I            PA3 (IN3 ) mux=1 */
        {  5U,  3U,  4U,  8U }, /* (1, 9) O            PA3 (IN3 ) mux=4 */
        {  6U,  5U,  1U,  9U }, /* (1,10) P            PA5 (IN5 ) mux=1 */
        {  6U,  5U,  4U,  9U }, /* (1,11) [            PA5 (IN5 ) mux=4 */
        {  7U,  6U,  4U, 10U }, /* (1,12) ]            PA6 (IN6 ) mux=4 */
        {  8U,  7U,  6U, 11U }, /* (1,13) \            PA7 (IN7 ) mux=6 */
    },
    { /* Row 2 */
        {  0U,  9U,  3U,  3U }, /* (2, 0) Caps Lock    PB1 (IN9 ) mux=3 */
        {  1U, 15U,  0U,  4U }, /* (2, 1) A            PC5 (IN15) mux=0 */
        {  1U, 15U,  5U,  4U }, /* (2, 2) S            PC5 (IN15) mux=5 */
        {  2U,  0U,  0U,  5U }, /* (2, 3) D            PA0 (IN0 ) mux=0 */
        {  2U,  0U,  5U,  5U }, /* (2, 4) F            PA0 (IN0 ) mux=5 */
        {  3U,  1U,  0U,  6U }, /* (2, 5) G            PA1 (IN1 ) mux=0 */
        {  3U,  1U,  5U,  6U }, /* (2, 6) H            PA1 (IN1 ) mux=5 */
        {  4U,  2U,  7U,  7U }, /* (2, 7) J            PA2 (IN2 ) mux=7 */
        {  5U,  3U,  0U,  8U }, /* (2, 8) K            PA3 (IN3 ) mux=0 */
        {  5U,  3U,  5U,  8U }, /* (2, 9) L            PA3 (IN3 ) mux=5 */
        {  6U,  5U,  0U,  9U }, /* (2,10) ;            PA5 (IN5 ) mux=0 */
        {  6U,  5U,  7U,  9U }, /* (2,11) '            PA5 (IN5 ) mux=7 */
        { 0xFFU, 0xFFU, 0xFFU, 0xFFU }, /* empty */
        {  8U,  7U,  5U, 11U }, /* (2,13) Enter        PA7 (IN7 ) mux=5 */
    },
    { /* Row 3 */
        { 0xFFU, 0xFFU, 0xFFU, 0xFFU }, /* empty */
        {  0U,  9U,  4U,  3U }, /* (3, 1) Left Shift   PB1 (IN9 ) mux=4 */
        { 0xFFU, 0xFFU, 0xFFU, 0xFFU }, /* empty */
        {  1U, 15U,  7U,  4U }, /* (3, 3) Z            PC5 (IN15) mux=7 */
        {  2U,  0U,  3U,  5U }, /* (3, 4) X            PA0 (IN0 ) mux=3 */
        {  2U,  0U,  7U,  5U }, /* (3, 5) C            PA0 (IN0 ) mux=7 */
        {  3U,  1U,  3U,  6U }, /* (3, 6) V            PA1 (IN1 ) mux=3 */
        {  3U,  1U,  7U,  6U }, /* (3, 7) B            PA1 (IN1 ) mux=7 */
        {  4U,  2U,  5U,  7U }, /* (3, 8) N            PA2 (IN2 ) mux=5 */
        {  5U,  3U,  3U,  8U }, /* (3, 9) M            PA3 (IN3 ) mux=3 */
        {  5U,  3U,  7U,  8U }, /* (3,10) ,            PA3 (IN3 ) mux=7 */
        {  6U,  5U,  3U,  9U }, /* (3,11) .            PA5 (IN5 ) mux=3 */
        {  7U,  6U,  0U, 10U }, /* (3,12) /            PA6 (IN6 ) mux=0 */
        {  8U,  7U,  3U, 11U }, /* (3,13) Right Shift  PA7 (IN7 ) mux=3 */
    },
    { /* Row 4 */
        {  0U,  9U,  6U,  3U }, /* (4, 0) Left Ctrl    PB1 (IN9 ) mux=6 */
        {  0U,  9U,  7U,  3U }, /* (4, 1) Left Win     PB1 (IN9 ) mux=7 */
        {  1U, 15U,  3U,  4U }, /* (4, 2) Left Alt     PC5 (IN15) mux=3 */
        { 0xFFU, 0xFFU, 0xFFU, 0xFFU }, /* empty */
        { 0xFFU, 0xFFU, 0xFFU, 0xFFU }, /* empty */
        { 0xFFU, 0xFFU, 0xFFU, 0xFFU }, /* empty */
        {  4U,  2U,  3U,  7U }, /* (4, 6) Space        PA2 (IN2 ) mux=3 */
        { 0xFFU, 0xFFU, 0xFFU, 0xFFU }, /* empty */
        { 0xFFU, 0xFFU, 0xFFU, 0xFFU }, /* empty */
        {  6U,  5U,  5U,  9U }, /* (4, 9) Right Alt    PA5 (IN5 ) mux=5 */
        {  7U,  6U,  3U, 10U }, /* (4,10) Menu         PA6 (IN6 ) mux=3 */
        {  8U,  7U,  0U, 11U }, /* (4,11) Right Ctrl   PA7 (IN7 ) mux=0 */
        {  8U,  7U,  1U, 11U }, /* (4,12) Fn           PA7 (IN7 ) mux=1 */
        { 0xFFU, 0xFFU, 0xFFU, 0xFFU }, /* empty */
    },
};

#ifdef __cplusplus
}
#endif

#endif /* MAD60HE_V2_HW_MAP_H */
