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

#include "hardware/hardware.h"

#include "at32f402_405.h"
#include "hid.h"
#include "tusb.h"

/**
 * @brief Initialize the clock
 *
 * @return None
 */
static void board_clock_init(void) {
  // Reset the CRM
  crm_reset();
  // Configure flash PSR register with 5 wait states for 168MHz system clock
  flash_psr_set(FLASH_WAIT_CYCLE_5);
  // Enable PWC peripheral clock
  crm_periph_clock_enable(CRM_PWC_PERIPH_CLOCK, TRUE);
  // Set power LDO output voltage to 1.2V to support 168MHz system clock (up to 192MHz)
  pwc_ldo_output_voltage_set(PWC_LDO_OUTPUT_1V2);
  // Set clock source to HSE
  crm_clock_source_enable(CRM_CLOCK_SOURCE_HEXT, TRUE);

  // Wait for HSE to stabilize
  while (crm_hext_stable_wait() == ERROR)
    ;

  // Configure PLL to 168MHz, assuming HSE is 12MHz (VCO = 12 * 56 / 1 = 672MHz, /4 = 168MHz)
  crm_pll_config(CRM_PLL_SOURCE_HEXT, 56, 1, CRM_PLL_FP_4);
  // Configure PLLU to exact 48.000MHz (672MHz / 14) for USB
  crm_pllu_div_set(CRM_PLL_FU_14);
  // Enable PLL as system clock source
  crm_clock_source_enable(CRM_CLOCK_SOURCE_PLL, TRUE);

  // Wait for PLL to stabilize
  while (crm_flag_get(CRM_PLL_STABLE_FLAG) != SET)
    ;

  // Configure AHB clock
  crm_ahb_div_set(CRM_AHB_DIV_1);
  // Configure APB2 clock
  crm_apb2_div_set(CRM_APB2_DIV_1);
  // Configure APB1 clock
  crm_apb1_div_set(CRM_APB1_DIV_2);
  // Enable auto step mode before switching system clock source to PLL
  crm_auto_step_mode_enable(TRUE);
  // Select PLL as system clock source
  crm_sysclk_switch(CRM_SCLK_PLL);

  // Wait for system clock to finish switching
  while (crm_sysclk_switch_status_get() != CRM_SCLK_PLL)
    ;

  // Disable auto step mode after switching system clock source
  crm_auto_step_mode_enable(FALSE);
  // Update system core clock variable
  system_core_clock_update();
}

#if defined(BOARD_USB_FS)
/**
 * @brief Reduce power consumption of USB HS PHY when not initialized (FAQ0148)
 *
 * @return None
 */
static void board_reduce_power_consumption(void) {
  volatile uint32_t delay = F_CPU / 1000;

  // Wait for HSE to stabilize
  while (crm_hext_stable_wait() == ERROR)
    ;

  // Configure HS PHY clock source to HSE to support power down
  crm_usb_phy12_clock_select(CRM_USB_PHY12_CLOCK_HEXT_DIV_1);
  crm_periph_clock_enable(CRM_OTGHS_PERIPH_CLOCK, TRUE);

  // Enable power down mode
  OTG2_GLOBAL->gccfg_bit.pwrdown = TRUE;
  OTG2_GLOBAL->gccfg_bit.vbusig = TRUE;

  // Set USB mode to device
  usb_global_set_mode(OTG2_GLOBAL, OTG_DEVICE_MODE);
  usb_connect(OTG2_GLOBAL);

  // Roughly 1ms delay to enter suspend mode
  while (delay--) {
    if (usb_suspend_status_get(OTG2_GLOBAL) == SET)
      break;
  }

  // Wait for HS PHY clock source to stabilize
  OTG2_GLOBAL->gccfg_bit.wait_clk_rcv = TRUE;
  // Stop USB PHY clock to reduce power consumption
  usb_stop_phy_clk(OTG2_GLOBAL);
  // Disable power down mode
  OTG2_GLOBAL->gccfg_bit.pwrdown = FALSE;
}
#endif

#if defined(BOARD_USB_FS)
static otg_global_type *otg_global = OTG1_GLOBAL;
#elif defined(BOARD_USB_HS)
static otg_global_type *otg_global = OTG2_GLOBAL;
#else
#error "USB peripheral not defined"
#endif

/**
 * @brief Initialize the USB
 *
 * @return None
 */
static void board_usb_init(void) {
#if defined(BOARD_USB_FS)
  board_reduce_power_consumption();

  // Configure USB FS clock
  crm_periph_clock_enable(CRM_GPIOA_PERIPH_CLOCK, TRUE);
  crm_periph_clock_enable(CRM_OTGFS1_PERIPH_CLOCK, TRUE);
#elif defined(BOARD_USB_HS)
  // Configure USB HS clock (explicit 12 MHz HEXT PHY reference)
  crm_periph_clock_enable(CRM_GPIOB_PERIPH_CLOCK, TRUE);
  crm_usb_phy12_clock_select(CRM_USB_PHY12_CLOCK_HEXT_DIV_1);
  crm_periph_clock_enable(CRM_OTGHS_PERIPH_CLOCK, TRUE);
#if defined(MAD60HE_V2_SAFE_BOOT)
  // Clean-reset OTGHS1 just like stock HE 1.01 (0x08020928) in case DuckBread IAP used it
  crm_periph_reset(CRM_OTGHS_PERIPH_RESET, TRUE);
  crm_periph_reset(CRM_OTGHS_PERIPH_RESET, FALSE);
#endif
#endif

  // Configure PLLU for USB
  crm_pllu_output_set(TRUE);

  // Wait for PLLU output to stabilize
  while (crm_flag_get(CRM_PLLU_STABLE_FLAG) != SET)
    ;

  // Configure USB clock source to PLLU
  crm_usb_clock_source_select(CRM_USB_CLOCK_SOURCE_PLLU);

  // Ignore USB FS VBUS sensing
  otg_global->gccfg_bit.vbusig = TRUE;
#if defined(BOARD_USB_FS)
  // Set NVIC priority for USB FS interrupt (priority 1)
  NVIC_SetPriority(OTGFS1_IRQn, 1);
#elif defined(BOARD_USB_HS)
  // Set NVIC priority for USB HS interrupt (priority 1)
  NVIC_SetPriority(OTGHS_IRQn, 1);
#endif
}

//--------------------------------------------------------------------+
// TMR2 Zero-IRQ USB HS SOF Phase-Lock & Sleep Peripheral Clock-Gating
//--------------------------------------------------------------------+

#define USB_HS_UFRAME_TICKS      21000UL /* 168 MHz / 8,000 Hz = 125.000 us exact */
#define USB_HS_SOF_STALE_TICKS   24000UL /* 142.9 us: proves SOF fired this microframe */
#define USB_HS_COMMIT_LEAD_TICKS  4200UL /* 25.0 us before host IN token (absorbs +/-15 us hub jitter) */
#define USB_HS_TIN_SNAP_TICKS     3360   /* 20.0 us: snap immediately if host reschedules slot */
#define USB_HS_XFRC_OFFSET_TICKS   420UL /* 2.5 us: DIEPINT1.XFERC lags actual host IN token */

static volatile uint32_t usb_sof_tin_ticks = 0UL;
static volatile bool usb_sof_tin_valid = false;
static volatile bool usb_sof_hs_active = false;
static volatile uint32_t usb_sof_jitter_ticks_ema = 0UL;
static volatile uint32_t usb_sof_commit_lead_ema = 0UL;
static volatile uint16_t board_pvm_brownout_cnt = 0U;

static void board_usb_sof_timer_init(void) {
  crm_periph_clock_enable(CRM_TMR2_PERIPH_CLOCK, TRUE);
  tmr_reset(TMR2);
  /* REQUIRED: enable 32-bit plus mode BEFORE tmr_base_init so TMR2->pr is 32-bit */
  tmr_32_bit_function_enable(TMR2, TRUE);
  tmr_base_init(TMR2, 0xFFFFFFFFUL, 0U);
  tmr_cnt_dir_set(TMR2, TMR_COUNT_UP);
#if defined(BOARD_USB_HS)
  tmr_iremap_config(TMR2, TMR2_OTG_HS_SOF);
#else
  tmr_iremap_config(TMR2, TMR2_OTG_FS_SOF);
#endif
  tmr_trigger_input_select(TMR2, TMR_SUB_INPUT_SEL_IS3);
  tmr_sub_mode_select(TMR2, TMR_SUB_RESET_MODE);
  TMR2->cval = 0UL;
  TMR2->ists = 0UL;
  TMR2->iden = 0UL; /* Zero TMR2 interrupts! */
  tmr_counter_enable(TMR2, TRUE);
}

static void board_configure_sleep_clocks(void) {
  /* Gate 27 strictly unused peripherals during WFI Sleep.
   * Explicitly KEEP ON: SRAM, FLASH, DMA1, OTGFHS, OTGHSPHY, TMR2, TMR3, ADC1,
   * GPIOA/B/C/D/F, SPI3, CRC, SCFG, and PWC (needed for PVM brownout guard). */
  static const crm_periph_clock_lowpower_type disable_in_sleep[] = {
      CRM_DMA2_PERIPH_LOWPOWER,
#if defined(BOARD_USB_HS)
      CRM_OTGFS1_PERIPH_LOWPOWER,
#else
      CRM_OTGFHS_PERIPH_LOWPOWER,
      CRM_OTGHSPHY_PERIPH_LOWPOWER,
#endif
      CRM_QSPI1_PERIPH_LOWPOWER,
      CRM_TMR4_PERIPH_LOWPOWER,
      CRM_TMR6_PERIPH_LOWPOWER,
      CRM_TMR7_PERIPH_LOWPOWER,
      CRM_TMR13_PERIPH_LOWPOWER,
      CRM_TMR14_PERIPH_LOWPOWER,
      CRM_WWDT_PERIPH_LOWPOWER,
      CRM_SPI2_PERIPH_LOWPOWER,
      CRM_USART2_PERIPH_LOWPOWER,
      CRM_USART3_PERIPH_LOWPOWER,
      CRM_USART4_PERIPH_LOWPOWER,
      CRM_USART5_PERIPH_LOWPOWER,
      CRM_I2C1_PERIPH_LOWPOWER,
      CRM_I2C2_PERIPH_LOWPOWER,
      CRM_I2C3_PERIPH_LOWPOWER,
      CRM_CAN1_PERIPH_LOWPOWER,
      CRM_UART7_PERIPH_LOWPOWER,
      CRM_UART8_PERIPH_LOWPOWER,
      CRM_TMR1_PERIPH_LOWPOWER,
      CRM_USART1_PERIPH_LOWPOWER,
      CRM_USART6_PERIPH_LOWPOWER,
      CRM_SPI1_PERIPH_LOWPOWER,
      CRM_TMR9_PERIPH_LOWPOWER,
      CRM_TMR10_PERIPH_LOWPOWER,
      CRM_TMR11_PERIPH_LOWPOWER,
      CRM_I2SF5_PERIPH_LOWPOWER,
      CRM_ACC_PERIPH_LOWPOWER,
  };
  for (uint32_t i = 0U; i < M_ARRAY_SIZE(disable_in_sleep); i++) {
    crm_periph_lowpower_mode_enable(disable_in_sleep[i], FALSE);
  }
}

HMK_RAMFUNC static void board_usb_sof_phase_reset(void) {
  usb_sof_tin_valid = false;
  usb_sof_hs_active = false;
  usb_sof_jitter_ticks_ema = 0UL;
  usb_sof_commit_lead_ema = 0UL;
  TMR2->ists = 0UL;
}

HMK_RAMFUNC static void board_usb_sof_capture_ep1_xfrc(void) {
#if defined(BOARD_USB_HS)
  const uint32_t now = TMR2->cval;
  if (now >= USB_HS_SOF_STALE_TICKS || TMR2->ists_bit.trgif == 0U ||
      OTG_DEVICE(OTG2_GLOBAL)->dsts_bit.enumspd != USB_DSTS_HIGH_SPEED) {
    usb_sof_tin_valid = false;
    usb_sof_hs_active = false;
    return;
  }
  const uint32_t raw_sample =
      (now < USB_HS_UFRAME_TICKS) ? now : (USB_HS_UFRAME_TICKS - 1UL);
  const uint32_t sample =
      (raw_sample >= USB_HS_XFRC_OFFSET_TICKS)
          ? (raw_sample - USB_HS_XFRC_OFFSET_TICKS)
          : (USB_HS_UFRAME_TICKS + raw_sample - USB_HS_XFRC_OFFSET_TICKS);
  usb_sof_hs_active = true;
  if (!usb_sof_tin_valid) {
    usb_sof_tin_ticks = sample;
    usb_sof_tin_valid = true;
    usb_sof_jitter_ticks_ema = 0UL;
    return;
  }
  int32_t err = (int32_t)sample - (int32_t)usb_sof_tin_ticks;
  if (err > (int32_t)(USB_HS_UFRAME_TICKS / 2UL)) {
    err -= (int32_t)USB_HS_UFRAME_TICKS;
  } else if (err < -(int32_t)(USB_HS_UFRAME_TICKS / 2UL)) {
    err += (int32_t)USB_HS_UFRAME_TICKS;
  }
  const uint32_t abs_err = (uint32_t)(err < 0 ? -err : err);
  int32_t next;
  if (err > USB_HS_TIN_SNAP_TICKS || err < -USB_HS_TIN_SNAP_TICKS) {
    next = (int32_t)sample;
    usb_sof_jitter_ticks_ema = 0UL;
  } else {
    next = (int32_t)usb_sof_tin_ticks + (err >> 3);
    usb_sof_jitter_ticks_ema =
        ((usb_sof_jitter_ticks_ema * 7UL) + abs_err + 4UL) >> 3U;
  }
  if (next < 0) {
    next += (int32_t)USB_HS_UFRAME_TICKS;
  } else if (next >= (int32_t)USB_HS_UFRAME_TICKS) {
    next -= (int32_t)USB_HS_UFRAME_TICKS;
  }
  usb_sof_tin_ticks = (uint32_t)next;
#endif
}

void board_record_pvm_brownout(void) {
  if (board_pvm_brownout_cnt < UINT16_MAX) {
    board_pvm_brownout_cnt++;
  }
}

uint16_t board_get_pvm_brownout_count(void) { return board_pvm_brownout_cnt; }

HMK_RAMFUNC void board_usb_sof_record_commit(void) {
  uint32_t until_in = 0UL;
  if (board_usb_sof_ticks_until_in(&until_in)) {
    if (usb_sof_commit_lead_ema == 0UL) {
      usb_sof_commit_lead_ema = until_in;
    } else {
      usb_sof_commit_lead_ema =
          ((usb_sof_commit_lead_ema * 7UL) + until_in + 4UL) >> 3U;
    }
  }
}

void board_usb_sof_get_stats(bool *locked_out, uint16_t *scan_to_usb_us_out,
                             uint16_t *jitter_us_x10_out) {
  uint32_t until_in = 0UL;
  const bool locked = board_usb_sof_ticks_until_in(&until_in);
  if (locked_out != NULL)
    *locked_out = locked;
  if (scan_to_usb_us_out != NULL) {
    *scan_to_usb_us_out =
        locked ? (uint16_t)((usb_sof_commit_lead_ema + 84UL) / 168UL) : 0U;
  }
  if (jitter_us_x10_out != NULL) {
    *jitter_us_x10_out =
        locked ? (uint16_t)((usb_sof_jitter_ticks_ema * 10UL + 84UL) / 168UL)
               : 0U;
  }
}

HMK_RAMFUNC bool
board_usb_kb_should_defer_commit(uint32_t *ticks_until_in_out) {
#if defined(BOARD_USB_HS)
  if (!usb_sof_tin_valid || !usb_sof_hs_active) {
    return false;
  }
  if (TMR2->ists_bit.trgif == 0U ||
      OTG_DEVICE(OTG2_GLOBAL)->dsts_bit.enumspd != USB_DSTS_HIGH_SPEED) {
    usb_sof_tin_valid = false;
    return false;
  }
  const uint32_t now = TMR2->cval;
  if (now >= USB_HS_SOF_STALE_TICKS) {
    usb_sof_tin_valid = false;
    return false;
  }
  const uint32_t phase =
      (now < USB_HS_UFRAME_TICKS) ? now : (USB_HS_UFRAME_TICKS - 1UL);
  const uint32_t tin = usb_sof_tin_ticks;
  const uint32_t until_in = (tin >= phase)
                                ? (tin - phase)
                                : (USB_HS_UFRAME_TICKS - phase + tin);
  if (ticks_until_in_out != NULL) {
    *ticks_until_in_out = until_in;
  }
  return (until_in > USB_HS_COMMIT_LEAD_TICKS);
#else
  (void)ticks_until_in_out;
  return false;
#endif
}

HMK_RAMFUNC bool board_usb_sof_ticks_until_in(uint32_t *ticks_out) {
#if defined(BOARD_USB_HS)
  if (!usb_sof_tin_valid || !usb_sof_hs_active || TMR2->ists_bit.trgif == 0U) {
    return false;
  }
  const uint32_t now = TMR2->cval;
  if (now >= USB_HS_SOF_STALE_TICKS) {
    return false;
  }
  const uint32_t phase =
      (now < USB_HS_UFRAME_TICKS) ? now : (USB_HS_UFRAME_TICKS - 1UL);
  const uint32_t tin = usb_sof_tin_ticks;
  *ticks_out = (tin >= phase) ? (tin - phase)
                              : (USB_HS_UFRAME_TICKS - phase + tin);
  return true;
#else
  (void)ticks_out;
  return false;
#endif
}

#if !defined(MAD60HE_V2_SAFE_BOOT)
static void board_bootloader_jump(void) {
  volatile const uint32_t *bootloader_vector =
      (volatile const uint32_t *)BOOTLOADER_ADDR;
  uint32_t sp = bootloader_vector[0];
  uint32_t bootloader_entry = bootloader_vector[1];

  SysTick->CTRL = 0;
  SysTick->LOAD = 0;
  SysTick->VAL = 0;

  // Disable all interrupts
  NVIC->ICER[0] = 0xFFFFFFFF;
  NVIC->ICER[1] = 0xFFFFFFFF;
  NVIC->ICER[2] = 0xFFFFFFFF;
  NVIC->ICER[3] = 0xFFFFFFFF;

  SCB->VTOR = (uint32_t)BOOTLOADER_ADDR;

  // Set stack pointer
  __set_MSP(sp);
  __set_PSP(sp);

  ((void (*)(void))bootloader_entry)();
  while (1)
    ;
}
#endif

extern uint32_t _board_bootloader_flag[];
#define BOARD_BOOTLOADER_FLAG _board_bootloader_flag[0]

#if defined(MAD60HE_V2_SAFE_BOOT)
#define MAD60_BOOT_HDR_MAGIC   0x3036444DUL /* "MD60" */
#define MAD60_CRASH_MAGIC      0xBAD0BEEFUL
#define MAD60_MAX_APP_LEN      (120UL * 1024UL) /* 0x08010000..0x0802DFFF */

extern volatile uint32_t _mad60_crash_cookie[];
#define MAD60_CRASH_COOKIE (_mad60_crash_cookie[0])

typedef struct {
  uint32_t magic;
  uint32_t app_len;
  uint32_t app_crc32;
  uint32_t reserved;
} mad60_boot_hdr_t;

/* Pinned inside Page 0 right after .isr_vector; patched by tools/verify_firmware.py pack */
__attribute__((used, section(".mad60_boot_hdr")))
const mad60_boot_hdr_t mad60_boot_hdr = {
    .magic = MAD60_BOOT_HDR_MAGIC,
    .app_len = 0UL,
    .app_crc32 = 0UL,
    .reserved = 0UL,
};

/* Pinned in Page 0: unconditionally drop into untouched DuckBread IAP (373B:210D).
 * Zero external calls so this works even if only Page 0 was written before power loss! */
__attribute__((noreturn, noinline, optimize("Os"), section(".text.mad60_boot_safe")))
static void mad60_reboot_to_duckbread(void) {
  __disable_irq();
  MAD60_CRASH_COOKIE = 0UL;
  BOARD_BOOTLOADER_FLAG = BOOTLOADER_MAGIC;
  /* Clear hardware reset flags (including WDTRSTF) before SYSRESETREQ */
  CRM->ctrlsts_bit.rstfc = 1U;
  for (volatile uint32_t i = 0UL; i < 16UL && CRM->ctrlsts_bit.rstfc != 0U; i++)
    ;
  __DSB();
  __ISB();
  /* Inline NVIC_SystemReset() so we never branch outside Page 0 */
  SCB->AIRCR = (uint32_t)((0x5FAUL << SCB_AIRCR_VECTKEY_Pos) |
                          (SCB->AIRCR & SCB_AIRCR_PRIGROUP_Msk) |
                          SCB_AIRCR_SYSRESETREQ_Msk);
  __DSB();
  while (1)
    ;
}

/* Pinned in Page 0: power-outage shield — verifies full flash image CRC32 before
 * touching .data/.bss/SystemInit/clocks/USB. Zero external calls! */
__attribute__((noinline, optimize("Os"), section(".text.mad60_boot_safe")))
static void mad60_verify_app_crc(void) {
  const volatile mad60_boot_hdr_t *hdr = &mad60_boot_hdr;
  const uint32_t hdr_addr = (uint32_t)(uintptr_t)&mad60_boot_hdr;
  const uint32_t len_off = (hdr_addr - MAD60_APP_BASE_ADDR) + 4UL;
  const uint32_t crc_end_off = len_off + 8UL; /* skips app_len + app_crc32 */

  if (hdr->magic != MAD60_BOOT_HDR_MAGIC)
    mad60_reboot_to_duckbread();

  const uint32_t app_len = hdr->app_len;
  if (app_len == 0UL)
    return; /* Unpacked dev ELF */
  if (app_len < 0x200UL || app_len > MAD60_MAX_APP_LEN)
    mad60_reboot_to_duckbread();

  const volatile uint8_t *base =
      (const volatile uint8_t *)(uintptr_t)MAD60_APP_BASE_ADDR;
  /* 16-entry nibble CRC32 LUT (IEEE 802.3 poly 0xEDB88320, +64 B in Page 0,
   * 4x faster cold-boot verification: ~450 ms -> ~115 ms @ 8 MHz HSI). */
  __attribute__((section(".rodata.mad60_boot_safe"))) static const uint32_t
      crc_nib[16] = {
          0x00000000UL, 0x1DB71064UL, 0x3B6E20C8UL, 0x26D930ACUL,
          0x76DC4190UL, 0x6B6B51F4UL, 0x4DB26158UL, 0x5005713CUL,
          0xEDB88320UL, 0xF00F9344UL, 0xD6D6A3E8UL, 0xCB61B38CUL,
          0x9B64C2B0UL, 0x86D3D2D4UL, 0xA00AE278UL, 0xBDBDF21CUL,
      };
  uint32_t crc = 0xFFFFFFFFUL;
  for (uint32_t i = 0UL; i < app_len; i++) {
    uint8_t b = (i >= len_off && i < crc_end_off) ? 0U : base[i];
    crc ^= (uint32_t)b;
    crc = (crc >> 4UL) ^ crc_nib[crc & 0x0FUL];
    crc = (crc >> 4UL) ^ crc_nib[crc & 0x0FUL];
  }
  crc ^= 0xFFFFFFFFUL;

  if (crc != hdr->app_crc32)
    mad60_reboot_to_duckbread();
}

extern uint32_t _siramfunc[], _sramfunc[], _eramfunc[];
extern uint32_t _sidata[], _sdata[], _edata[], _sbss[], _ebss[];
extern void SystemInit(void);
extern void __libc_init_array(void);
extern int main(void);

/* Override weak Reset_Handler right inside Page 0:
 * 1. Mask IRQs, stop SysTick, clear all NVIC enables/pendings, set SCB->VTOR = 0x08010000
 * 2. Run 100% Page-0 self-contained CRC32 over entire flash image
 * 3. Only if all pages are intact, copy .data & .ramfunc, zero .bss, call SystemInit,
 *    immediately restore SCB->VTOR (SystemInit resets VTOR to 0x08000000!),
 *    then run __libc_init_array & main! */
__attribute__((noreturn, optimize("Os"), section(".text.mad60_boot_safe")))
void Reset_Handler(void) {
  __disable_irq();
  SysTick->CTRL = 0UL;
  for (uint32_t i = 0UL; i < 4UL; i++) {
    NVIC->ICER[i] = 0xFFFFFFFFUL;
    NVIC->ICPR[i] = 0xFFFFFFFFUL;
  }

  SCB->VTOR = (uint32_t)MAD60_APP_BASE_ADDR;
  __DSB();
  __ISB();

  mad60_verify_app_crc();

  uint32_t *src = _sidata;
  uint32_t *dst = _sdata;
  while (dst < _edata)
    *dst++ = *src++;
  src = _siramfunc;
  dst = _sramfunc;
  while (dst < _eramfunc)
    *dst++ = *src++;
  dst = _sbss;
  while (dst < _ebss)
    *dst++ = 0UL;

  SystemInit();
  /* SystemInit() overwrites SCB->VTOR = 0x08000000 — restore before constructors! */
  SCB->VTOR = (uint32_t)MAD60_APP_BASE_ADDR;
  __DSB();
  __ISB();

  __libc_init_array();
  (void)main();
  mad60_reboot_to_duckbread();
}

/* Start hardware WDT (~4.37 s worst-case @ 60 kHz LICK / ~6.55 s typ @ 40 kHz).
 * Enable WDT first to force LICK on, then wait for DIVF/RLDF clock-domain sync. */
static void mad60_wdt_start(void) {
  wdt_enable();
  wdt_register_write_enable(TRUE);
  wdt_divider_set(WDT_CLK_DIV_64);
  wdt_reload_value_set(4095U);
  while (wdt_flag_get(WDT_DIVF_UPDATE_FLAG) != RESET ||
         wdt_flag_get(WDT_RLDF_UPDATE_FLAG) != RESET)
    ;
  wdt_counter_reload();
}

static volatile bool mad60_boot_confirmed = false;

void board_mark_boot_healthy(void) {
  MAD60_CRASH_COOKIE = 0UL;
  mad60_boot_confirmed = true;
}

bool board_is_boot_healthy(void) { return mad60_boot_confirmed; }

/* Fault & NMI handlers pinned in Page 0: any fault immediately returns to 373B:210D */
__attribute__((optimize("Os"), section(".text.mad60_boot_safe")))
void NMI_Handler(void) { mad60_reboot_to_duckbread(); }

__attribute__((optimize("Os"), section(".text.mad60_boot_safe")))
void HardFault_Handler(void) { mad60_reboot_to_duckbread(); }

__attribute__((optimize("Os"), section(".text.mad60_boot_safe")))
void MemManage_Handler(void) { mad60_reboot_to_duckbread(); }

__attribute__((optimize("Os"), section(".text.mad60_boot_safe")))
void BusFault_Handler(void) { mad60_reboot_to_duckbread(); }

__attribute__((optimize("Os"), section(".text.mad60_boot_safe")))
void UsageFault_Handler(void) { mad60_reboot_to_duckbread(); }

static void board_park_unused_gpios(void) {
  gpio_init_type gpio_init_struct;

  crm_periph_clock_enable(CRM_GPIOA_PERIPH_CLOCK, TRUE);
  crm_periph_clock_enable(CRM_GPIOB_PERIPH_CLOCK, TRUE);
  crm_periph_clock_enable(CRM_GPIOC_PERIPH_CLOCK, TRUE);

  gpio_default_para_init(&gpio_init_struct);
  gpio_init_struct.gpio_mode = GPIO_MODE_ANALOG;
  gpio_init_struct.gpio_pull = GPIO_PULL_NONE;

  // Strictly verified-unused GPIOA pins (never touch PA0..PA7 ADC, PA13/PA14 SWD)
  gpio_init_struct.gpio_pins =
      (uint32_t)(GPIO_PINS_8 | GPIO_PINS_9 | GPIO_PINS_10 | GPIO_PINS_11 |
                 GPIO_PINS_12 | GPIO_PINS_15);
  gpio_init(GPIOA, &gpio_init_struct);

  // Strictly verified-unused GPIOB pins (never touch PB0/PB1 ADC, PB3..PB5 mux, PB14/PB15 USB HS)
  gpio_init_struct.gpio_pins =
      (uint32_t)(GPIO_PINS_2 | GPIO_PINS_6 | GPIO_PINS_7 | GPIO_PINS_8 |
                 GPIO_PINS_9 | GPIO_PINS_10 | GPIO_PINS_11 | GPIO_PINS_12 |
                 GPIO_PINS_13);
  gpio_init(GPIOB, &gpio_init_struct);

  // Strictly verified-unused GPIOC pins (never touch PC5 ADC, PC8..PC12 RGB SPI3/SDB/CS;
  // never touch GPIOD or GPIOF crystal/BOOT0)
  gpio_init_struct.gpio_pins =
      (uint32_t)(GPIO_PINS_0 | GPIO_PINS_1 | GPIO_PINS_2 | GPIO_PINS_3 |
                 GPIO_PINS_4 | GPIO_PINS_6 | GPIO_PINS_7 | GPIO_PINS_13 |
                 GPIO_PINS_14 | GPIO_PINS_15);
  gpio_init(GPIOC, &gpio_init_struct);
}

static void mad60_usb_disconnect_wait_30ms(void) {
  board_watchdog_feed();
  tud_disconnect();

  // ~30 ms wait so host sees clean USB soft-disconnect before MCU reset,
  // without touching DWT TRCENA/CYCCNT.
  const uint32_t systick_active_mask =
      SysTick_CTRL_ENABLE_Msk | SysTick_CTRL_TICKINT_Msk;
  if ((SysTick->CTRL & systick_active_mask) == systick_active_mask &&
      __get_PRIMASK() == 0UL) {
    const uint32_t start = timer_read();
    uint32_t guard = system_core_clock / 10UL;
    while (timer_elapsed(start) < 30U && guard > 0UL) {
      board_watchdog_feed();
      guard--;
    }
  } else {
    for (volatile uint32_t i = 0UL; i < (system_core_clock / 200UL); i++) {
      if ((i & 0xFFFFUL) == 0UL) {
        board_watchdog_feed();
      }
    }
  }
  board_watchdog_feed();
}
#endif

void board_init(void) {
#if defined(MAD60HE_V2_SAFE_BOOT)
  // 1. Ensure vector table points to app base (already restored after SystemInit)
  SCB->VTOR = (uint32_t)MAD60_APP_BASE_ADDR;
  __DSB();
  __ISB();

  // 2. Watchdog self-recovery: if prior boot hung (crash cookie still armed)
  //    or hardware WDT reset flag is set, immediately drop to 373B:210D.
  if (MAD60_CRASH_COOKIE == MAD60_CRASH_MAGIC ||
      crm_flag_get(CRM_WDT_RESET_FLAG) == SET) {
    mad60_reboot_to_duckbread();
  }

  // 3. Arm WDT + crash cookie BEFORE initializing clocks or USB
  MAD60_CRASH_COOKIE = MAD60_CRASH_MAGIC;
  __DSB();
  mad60_wdt_start();
#else
  // We need to enter the bootloader before the clock peripheral is initialized
  // since it is initialized differently in the bootloader.
  if (BOARD_BOOTLOADER_FLAG == BOOTLOADER_MAGIC) {
    // Clear the bootloader flag before jumping to the bootloader
    BOARD_BOOTLOADER_FLAG = 0;
    board_bootloader_jump();
  }
#endif

  // Configure NVIC priority group
  nvic_priority_group_config(NVIC_PRIORITY_GROUP_4);

  board_clock_init();
  /* P0-T3: Enable hardware 2.9 V PVM brown-out monitor (CRM_PWC clock ON) */
  pwc_pvm_level_select(PWC_PVM_VOLTAGE_2V9);
  pwc_power_voltage_monitor_enable(TRUE);
#if defined(MAD60HE_V2_SAFE_BOOT)
  board_park_unused_gpios();
#endif
  board_usb_init();
  board_usb_sof_timer_init();
  board_configure_sleep_clocks();
  /* RT-7: Clear SLEEPDEEP once so inline board_sleep_wfi() is just dsb; wfi */
  SCB->SCR &= ~SCB_SCR_SLEEPDEEP_Msk;

#if defined(MAD60HE_V2_SAFE_BOOT)
  /* L3-MPU: 3-region Cortex-M4 Hardware MPU (0 runtime cycles, 0 Page-0 B):
   * Region 0: 32 B NO_ACCESS+XN stack guard above _ebss
   * Region 1: 32 KB RO+Exec on active 4 KB sub-regions (.ramfunc)
   * Region 2: 64 KB RO+XN bootloader/EasyFlash fence (0x08000000..0x0800FFFF) */
  {
    extern uint32_t _eramfunc_mpu[], _stack_guard_start[];
    const uint32_t rf_sub =
        ((uint32_t)(uintptr_t)_eramfunc_mpu - (uint32_t)(uintptr_t)_sramfunc) >>
        12U;
    const uint32_t rf_srd =
        (rf_sub >= 8U) ? 0UL : ((0xFFUL << rf_sub) & 0xFFUL);

    MPU->CTRL = 0UL;
    MPU->RNR = 0UL;
    MPU->RBAR = (uint32_t)(uintptr_t)_stack_guard_start;
    MPU->RASR = MPU_RASR_XN_Msk | (0UL << MPU_RASR_AP_Pos) |
                (4UL << MPU_RASR_SIZE_Pos) | MPU_RASR_ENABLE_Msk;

    MPU->RNR = 1UL;
    MPU->RBAR = 0x20000000UL;
    MPU->RASR = (6UL << MPU_RASR_AP_Pos) | MPU_RASR_C_Msk | MPU_RASR_S_Msk |
                (rf_srd << MPU_RASR_SRD_Pos) | (14UL << MPU_RASR_SIZE_Pos) |
                MPU_RASR_ENABLE_Msk;

    MPU->RNR = 2UL;
    MPU->RBAR = 0x08000000UL;
    MPU->RASR = MPU_RASR_XN_Msk | (6UL << MPU_RASR_AP_Pos) | MPU_RASR_C_Msk |
                (15UL << MPU_RASR_SIZE_Pos) | MPU_RASR_ENABLE_Msk;

    SCB->SHCSR |= SCB_SHCSR_MEMFAULTENA_Msk;
    MPU->CTRL = MPU_CTRL_PRIVDEFENA_Msk | MPU_CTRL_ENABLE_Msk;
    __DSB();
    __ISB();
  }

  // Unmask interrupts only after VTOR, WDT, clocks, MPU, and USB setup complete
  __enable_irq();
#endif
}

void board_error_handler(void) {
#if defined(MAD60HE_V2_SAFE_BOOT)
  mad60_reboot_to_duckbread();
#else
  __disable_irq();
  while (1)
    ;
#endif
}

void board_reset(void) {
#if defined(MAD60HE_V2_SAFE_BOOT)
  mad60_usb_disconnect_wait_30ms();
  MAD60_CRASH_COOKIE = 0UL;
  __DSB();
#endif
  NVIC_SystemReset();
}

void board_enter_bootloader(void) {
#if defined(MAD60HE_V2_SAFE_BOOT)
  mad60_usb_disconnect_wait_30ms();
  mad60_reboot_to_duckbread();
#else
  // Set the bootloader flag
  BOARD_BOOTLOADER_FLAG = BOOTLOADER_MAGIC;

  // Reset the board to enter the bootloader
  NVIC_SystemReset();
#endif
}

uint32_t board_serial(char *buf) {
  const volatile uint8_t *uid = (const volatile uint8_t *)(0x1FFFF7E8);
  // Use the 96-bit unique ID as the serial number
  for (uint32_t i = 0; i < 12; i++) {
    buf[i * 2] = M_HEX(uid[i] >> 4);
    buf[i * 2 + 1] = M_HEX(uid[i] & 0x0F);
  }

  return 24;
}

uint32_t board_cycle_count(void) {
  if ((CoreDebug->DEMCR & CoreDebug_DEMCR_TRCENA_Msk) == 0UL ||
      (DWT->CTRL & DWT_CTRL_CYCCNTENA_Msk) == 0UL) {
    CoreDebug->DEMCR |= CoreDebug_DEMCR_TRCENA_Msk;
    DWT->CYCCNT = 0UL;
    DWT->CTRL |= DWT_CTRL_CYCCNTENA_Msk;
  }
  return DWT->CYCCNT;
}

//--------------------------------------------------------------------+
// Interrupt Handlers
//--------------------------------------------------------------------+

// AT32F405 has a weird behavior, where if it has an unstable D+/D- during
// startup, there will be a pending suspend interrupt before enumeration is
// complete. This caused TinyUSB internal state to get stuck in a suspend state.
// The issue was fixed in https://github.com/hathach/tinyusb/pull/3319.

static volatile bool usb_remote_wakeup_enabled = false;

void OTGFS1_IRQHandler(void) {
  const uint32_t gsts = OTG1_GLOBAL->gintsts;
  if (__builtin_expect((gsts & ((1UL << 12) | (1UL << 13) | (1UL << 31))) != 0UL,
                       0)) {
    // Re-open PHY clock cleanly when resuming or receiving a USB bus reset
    // directly out of suspend.
    usb_open_phy_clk(OTG1_GLOBAL);
  }
  tud_int_handler(0);
}

HMK_RAMFUNC void OTGHS_IRQHandler(void) {
  const uint32_t gsts = OTG2_GLOBAL->gintsts;
  /* Bit 12 = usbrst, Bit 13 = enumdone, Bit 31 = wkupint */
  if (__builtin_expect((gsts & ((1UL << 12) | (1UL << 13) | (1UL << 31))) != 0UL,
                       0)) {
    // Re-open PHY clock cleanly inline (RT-6: zero Flash veneer in OTGHS ISR!)
    OTG_PCGCCTL(OTG2_GLOBAL)->pcgcctl_bit.stoppclk = FALSE;
    if ((gsts & ((1UL << 12) | (1UL << 13))) != 0UL) {
      board_usb_sof_phase_reset();
    }
  }
  /* Bit 18 = ieptint; DAINT bit 1 = EP1 IN (0x81 KB); DIEPINT1 bit 0 = XFERC */
  if ((gsts & (1UL << 18)) != 0UL) {
    if ((OTG_DEVICE(OTG2_GLOBAL)->daint & (1UL << 1)) != 0UL) {
      if ((USB_INEPT(OTG2_GLOBAL, 1)->diepint & USB_OTG_DIEPINT_XFERC_FLAG) !=
          0UL) {
        board_usb_sof_capture_ep1_xfrc();
      }
    }
  }
  tud_int_handler(1);
}

bool board_usb_remote_wakeup_enabled(void) { return usb_remote_wakeup_enabled; }

bool board_usb_remote_wakeup(void) {
  if (!tud_suspended() || !usb_remote_wakeup_enabled)
    return false;

  // Re-open the OTG PHY clock BEFORE TinyUSB drives DCTL_RWUSIG so the PHY can
  // emit the K-state remote-wakeup signal out of sleep (~50 us PHY settle).
  usb_open_phy_clk(otg_global);
  __DSB();
  for (volatile uint32_t i = 0UL; i < 2100UL; i++) {
    __NOP();
  }
  if (!tud_remote_wakeup()) {
    if (tud_suspended())
      usb_stop_phy_clk(otg_global);
    return false;
  }
  return true;
}

//--------------------------------------------------------------------+
// TinyUSB Callbacks
//--------------------------------------------------------------------+

void tud_suspend_cb(bool remote_wakeup_en) {
  usb_remote_wakeup_enabled = remote_wakeup_en;
  board_usb_sof_phase_reset();
  // Stop PHY clock on suspend to save power
  usb_stop_phy_clk(otg_global);
}

void tud_resume_cb(void) {
  usb_remote_wakeup_enabled = false;
  board_usb_sof_phase_reset();
  usb_open_phy_clk(otg_global);
}

void tud_mount_cb(void) {
  usb_remote_wakeup_enabled = false;
  board_usb_sof_phase_reset();
  usb_open_phy_clk(otg_global);
  hid_on_usb_reset();
}

void tud_umount_cb(void) {
  usb_remote_wakeup_enabled = false;
  board_usb_sof_phase_reset();
  hid_on_usb_reset();
}
