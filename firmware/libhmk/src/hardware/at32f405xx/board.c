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
__attribute__((noreturn, noinline, section(".text.mad60_boot_safe")))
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
__attribute__((noinline, section(".text.mad60_boot_safe")))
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
  uint32_t crc = 0xFFFFFFFFUL;
  for (uint32_t i = 0UL; i < app_len; i++) {
    uint8_t b = (i >= len_off && i < crc_end_off) ? 0U : base[i];
    crc ^= (uint32_t)b;
    for (uint32_t bit = 0UL; bit < 8UL; bit++) {
      uint32_t mask = -(crc & 1UL);
      crc = (crc >> 1UL) ^ (0xEDB88320UL & mask);
    }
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
__attribute__((noreturn, section(".text.mad60_boot_safe")))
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

void board_watchdog_feed(void) { wdt_counter_reload(); }

void board_mark_boot_healthy(void) {
  MAD60_CRASH_COOKIE = 0UL;
  mad60_boot_confirmed = true;
}

bool board_is_boot_healthy(void) { return mad60_boot_confirmed; }

/* Fault & NMI handlers pinned in Page 0: any fault immediately returns to 373B:210D */
__attribute__((section(".text.mad60_boot_safe")))
void NMI_Handler(void) { mad60_reboot_to_duckbread(); }

__attribute__((section(".text.mad60_boot_safe")))
void HardFault_Handler(void) { mad60_reboot_to_duckbread(); }

__attribute__((section(".text.mad60_boot_safe")))
void MemManage_Handler(void) { mad60_reboot_to_duckbread(); }

__attribute__((section(".text.mad60_boot_safe")))
void BusFault_Handler(void) { mad60_reboot_to_duckbread(); }

__attribute__((section(".text.mad60_boot_safe")))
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
#if defined(MAD60HE_V2_SAFE_BOOT)
  board_park_unused_gpios();
#endif
  board_usb_init();

#if defined(MAD60HE_V2_SAFE_BOOT)
  // Unmask interrupts only after VTOR, WDT, clocks, and USB base setup complete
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

void board_sleep_wfi(void) {
  SCB->SCR &= ~SCB_SCR_SLEEPDEEP_Msk;
  __DSB();
  __WFI();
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
  if (OTG1_GLOBAL->gintsts_bit.usbrst || OTG1_GLOBAL->gintsts_bit.wkupint ||
      OTG1_GLOBAL->gintsts_bit.enumdone) {
    // Re-open PHY clock cleanly when resuming or receiving a USB bus reset
    // directly out of suspend.
    usb_open_phy_clk(OTG1_GLOBAL);
  }
  tud_int_handler(0);
}

void OTGHS_IRQHandler(void) {
  if (OTG2_GLOBAL->gintsts_bit.usbrst || OTG2_GLOBAL->gintsts_bit.wkupint ||
      OTG2_GLOBAL->gintsts_bit.enumdone) {
    // Re-open PHY clock cleanly when resuming or receiving a USB bus reset
    // directly out of suspend.
    usb_open_phy_clk(OTG2_GLOBAL);
  }
  tud_int_handler(1);
}

bool board_usb_remote_wakeup_enabled(void) { return usb_remote_wakeup_enabled; }

bool board_usb_remote_wakeup(void) {
  if (!tud_suspended() || !usb_remote_wakeup_enabled)
    return false;

  // Re-open the OTG PHY clock BEFORE TinyUSB drives DCTL_RWUSIG so the PHY can
  // emit the K-state remote-wakeup signal out of sleep.
  usb_open_phy_clk(otg_global);
  __DSB();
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
  // Stop PHY clock on suspend to save power
  usb_stop_phy_clk(otg_global);
}

void tud_resume_cb(void) {
  usb_remote_wakeup_enabled = false;
  usb_open_phy_clk(otg_global);
}

void tud_mount_cb(void) {
  usb_remote_wakeup_enabled = false;
  usb_open_phy_clk(otg_global);
}
