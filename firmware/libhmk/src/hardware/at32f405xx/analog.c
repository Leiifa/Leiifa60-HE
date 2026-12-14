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

// GPIO ports for each ADC channel
static gpio_type *channel_ports[] = {
    GPIOA, GPIOA, GPIOA, GPIOA, GPIOA, GPIOA, GPIOA, GPIOA,
    GPIOB, GPIOB, GPIOC, GPIOC, GPIOC, GPIOC, GPIOC, GPIOC,
};

_Static_assert(M_ARRAY_SIZE(channel_ports) == ADC_NUM_CHANNELS,
               "Invalid number of ADC channels");

// GPIO pins for each ADC channel
static const uint16_t channel_pins[] = {
    GPIO_PINS_0, GPIO_PINS_1, GPIO_PINS_2, GPIO_PINS_3,
    GPIO_PINS_4, GPIO_PINS_5, GPIO_PINS_6, GPIO_PINS_7,
    GPIO_PINS_0, GPIO_PINS_1, GPIO_PINS_0, GPIO_PINS_1,
    GPIO_PINS_2, GPIO_PINS_3, GPIO_PINS_4, GPIO_PINS_5,
};

_Static_assert(M_ARRAY_SIZE(channel_pins) == ADC_NUM_CHANNELS,
               "Invalid number of ADC channels");

#define ADC_DMA_BUF_LEN                                                        \
  (((ADC_NUM_MUX_INPUTS + ADC_NUM_RAW_INPUTS) > 4U)                            \
       ? (ADC_NUM_MUX_INPUTS + ADC_NUM_RAW_INPUTS)                             \
       : 4U)

#if ADC_NUM_MUX_INPUTS > 0
#define ADC_MUX_STATES (1U << ADC_NUM_MUX_SELECT_PINS)

// ADC channels connected to each multiplexer input
static const uint8_t mux_input_channels[] = ADC_MUX_INPUT_CHANNELS;

_Static_assert(M_ARRAY_SIZE(mux_input_channels) == ADC_NUM_MUX_INPUTS,
               "Invalid number of ADC multiplexer inputs");

// GPIO ports for each multiplexer select pin
static gpio_type *mux_select_ports[] = ADC_MUX_SELECT_PORTS;

_Static_assert(M_ARRAY_SIZE(mux_select_ports) == ADC_NUM_MUX_SELECT_PINS,
               "Invalid number of multiplexer select pins");

// GPIO pins for each multiplexer select pin
static const uint16_t mux_select_pins[] = ADC_MUX_SELECT_PINS;

_Static_assert(M_ARRAY_SIZE(mux_select_pins) == ADC_NUM_MUX_SELECT_PINS,
               "Invalid number of multiplexer select pins");

// Matrix containing the 1-indexed key index for each multiplexer state and ADC
// input channel (0 = unused/unconnected).
static const uint16_t mux_input_matrix[][ADC_NUM_MUX_INPUTS] =
    ADC_MUX_INPUT_MATRIX;

_Static_assert(M_ARRAY_SIZE(mux_input_matrix) == ADC_MUX_STATES,
               "Invalid number of multiplexer select pins");

// Precomputed active-only ADC sequence for each mux state:
// skips unconnected/floating mux slots to eliminate floating charge injection
// and maximize scan rate at 71.5-cycle sampling.
typedef struct {
  uint32_t osq1;
  uint32_t osq2;
  uint32_t osq3;
  uint8_t count;
  uint8_t key_idx[ADC_DMA_BUF_LEN];
} analog_mux_plan_t;

typedef enum {
  ANALOG_MODE_ACTIVE = 0,
  ANALOG_MODE_SUSPEND_WAKE,
  ANALOG_MODE_SUSPEND_OFF,
} analog_power_mode_t;

static analog_mux_plan_t mux_plans[ADC_MUX_STATES];
static analog_mux_plan_t health_plan;
static gpio_type *mux_atomic_port = NULL;
static uint32_t mux_scr_table[ADC_MUX_STATES];

static uint8_t current_mux_channel = 0U;
static bool in_health_scan = false;
static uint16_t tmr3_normal_pr = 0U;
static uint16_t tmr3_wake_div = 0U;
static volatile analog_power_mode_t analog_mode = ANALOG_MODE_ACTIVE;

static uint8_t brownout_bad_streak = 0U;
static uint8_t brownout_ok_streak = 0U;
#endif

#if ADC_NUM_RAW_INPUTS > 0
// ADC channels connected to each raw input
static const uint8_t raw_input_channels[] = ADC_RAW_INPUT_CHANNELS;

_Static_assert(M_ARRAY_SIZE(raw_input_channels) == ADC_NUM_RAW_INPUTS,
               "Invalid number of ADC raw inputs");

// Vector containing the key index for each raw input channel. If the value is
// 0 or > NUM_KEYS, the corresponding key is not connected.
static const uint16_t raw_input_vector[] = ADC_RAW_INPUT_VECTOR;

_Static_assert(M_ARRAY_SIZE(raw_input_vector) == ADC_NUM_RAW_INPUTS,
               "Invalid number of ADC raw inputs");
#endif

static adc_base_config_type adc_base_struct;
static dma_init_type dma_init_struct;
static gpio_init_type gpio_init_struct;

// Set to true when a complete full-board sweep has been published
static volatile bool adc_initialized = false;
// Monotonic counter incremented on every completed full-board ADC sweep
static volatile uint32_t adc_frame_seq = 0U;
// Buffer for DMA transfer
__attribute__((aligned(8))) static volatile uint16_t
    adc_buffer[ADC_DMA_BUF_LEN];
// Double-buffered tear-free ADC values for each key
static volatile uint16_t adc_values_bank[2][NUM_KEYS];
static volatile uint8_t adc_read_bank = 0U;
static uint8_t adc_write_bank = 1U;

// Decimated 4-channel health & die-temp telemetry (VREFINT, TEMP, PB0, PA4)
static volatile uint32_t health_seq = 0U;
static volatile uint16_t health_vrefint = 0U;
static volatile uint16_t health_temp = 0U;
static volatile uint16_t health_pb0 = 0U;
static volatile uint16_t health_pa4 = 0U;
static volatile bool health_valid = false;
static volatile bool health_brownout = false;

#if ADC_NUM_MUX_INPUTS > 0
static void analog_pack_osq(const uint8_t *channels, uint8_t count,
                            uint32_t *osq1, uint32_t *osq2, uint32_t *osq3) {
  uint32_t q1 = 0U;
  uint32_t q2 = 0U;
  uint32_t q3 = 0U;
  for (uint32_t r = 0U; r < count; r++) {
    const uint32_t ch = (uint32_t)channels[r] & 0x1FU;
    if (r < 6U) {
      q3 |= ch << (r * 5U);
    } else if (r < 12U) {
      q2 |= ch << ((r - 6U) * 5U);
    } else if (r < 16U) {
      q1 |= ch << ((r - 12U) * 5U);
    }
  }
  if (count > 0U) {
    q1 |= ((uint32_t)(count - 1U) & 0x0FU) << 20U;
  }
  *osq1 = q1;
  *osq2 = q2;
  *osq3 = q3;
}

static void analog_build_mux_plans(void) {
  // Detect whether all mux select pins share a single GPIO port for atomic SCR
  bool same_port = true;
  for (uint32_t i = 1U; i < ADC_NUM_MUX_SELECT_PINS; i++) {
    if (mux_select_ports[i] != mux_select_ports[0]) {
      same_port = false;
      break;
    }
  }
  mux_atomic_port = same_port ? mux_select_ports[0] : NULL;

  for (uint32_t m = 0U; m < ADC_MUX_STATES; m++) {
    uint32_t set_mask = 0U;
    uint32_t clr_mask = 0U;
    for (uint32_t b = 0U; b < ADC_NUM_MUX_SELECT_PINS; b++) {
      if ((m >> b) & 1U) {
        set_mask |= mux_select_pins[b];
      } else {
        clr_mask |= mux_select_pins[b];
      }
    }
    mux_scr_table[m] = (clr_mask << 16U) | set_mask;

    uint8_t channels[ADC_DMA_BUF_LEN];
    uint8_t n = 0U;
    for (uint32_t i = 0U; i < ADC_NUM_MUX_INPUTS; i++) {
      const uint16_t key = mux_input_matrix[m][i];
      if (key > 0U && key <= NUM_KEYS) {
        channels[n] = mux_input_channels[i];
        mux_plans[m].key_idx[n] = (uint8_t)(key - 1U);
        n++;
      }
    }
#if ADC_NUM_RAW_INPUTS > 0
    for (uint32_t i = 0U; i < ADC_NUM_RAW_INPUTS; i++) {
      const uint16_t key = raw_input_vector[i];
      if (key > 0U && key <= NUM_KEYS) {
        channels[n] = raw_input_channels[i];
        mux_plans[m].key_idx[n] = (uint8_t)(key - 1U);
        n++;
      }
    }
#endif
    if (n == 0U) {
      // Defensive fallback so an all-empty mux state never stalls DMA
      channels[0] = mux_input_channels[0];
      mux_plans[m].key_idx[0] = 0xFFU;
      n = 1U;
    }
    mux_plans[m].count = n;
    analog_pack_osq(channels, n, &mux_plans[m].osq1, &mux_plans[m].osq2,
                    &mux_plans[m].osq3);
  }

  // Precompute decimated 4-channel health plan: VREFINT (17), TEMP (16), PB0 (8), PA4 (4)
  static const uint8_t health_channels[4] = {
      (uint8_t)ADC_CHANNEL_17,
      (uint8_t)ADC_CHANNEL_16,
      (uint8_t)ADC_CHANNEL_8,
      (uint8_t)ADC_CHANNEL_4,
  };
  health_plan.count = 4U;
  for (uint32_t i = 0U; i < 4U; i++) {
    health_plan.key_idx[i] = 0xFFU;
  }
  analog_pack_osq(health_channels, 4U, &health_plan.osq1, &health_plan.osq2,
                  &health_plan.osq3);
}

__attribute__((always_inline)) static inline void
analog_set_mux(uint8_t state) {
  if (mux_atomic_port != NULL) {
    mux_atomic_port->scr = mux_scr_table[state];
  } else {
    for (uint32_t i = 0U; i < ADC_NUM_MUX_SELECT_PINS; i++) {
      gpio_bits_write(mux_select_ports[i], mux_select_pins[i],
                      (confirm_state)(((uint32_t)state >> i) & 1U));
    }
  }
}

__attribute__((always_inline)) static inline void
analog_arm_plan(const analog_mux_plan_t *plan) {
  DMA1_CHANNEL1->ctrl_bit.chen = FALSE;
  DMA1_CHANNEL1->dtcnt = plan->count;
  DMA1_CHANNEL1->maddr = (uint32_t)(uintptr_t)adc_buffer;
  DMA1_CHANNEL1->ctrl_bit.chen = TRUE;
  ADC1->osq1 = plan->osq1;
  ADC1->osq2 = plan->osq2;
  ADC1->osq3 = plan->osq3;
}

static void analog_tmr3_reconfig(uint16_t pr, uint16_t div) {
  // Hold TMR3 stopped and ADC1 external trigger disabled while latching shadow
  // PR/DIV via ovfswtr so no spurious TMR3_TRGOUT pulse can trigger ADC1.
  TMR3->ctrl1_bit.tmren = FALSE;
  ADC1->ctrl2_bit.octen = FALSE;
  TMR3->ctrl2_bit.ptos = TMR_PRIMARY_SEL_ENABLE;
  TMR3->pr = pr;
  TMR3->div = div;
  TMR3->swevt_bit.ovfswtr = TRUE;
  __DSB();
  TMR3->ists = 0U;
  TMR3->cval = 0U;
  TMR3->ctrl2_bit.ptos = TMR_PRIMARY_SEL_OVERFLOW;
}
#endif

void analog_init(void) {
  // Enable peripheral clocks
  crm_periph_clock_enable(CRM_ADC1_PERIPH_CLOCK, TRUE);
  crm_periph_clock_enable(CRM_DMA1_PERIPH_CLOCK, TRUE);
  crm_periph_clock_enable(CRM_GPIOA_PERIPH_CLOCK, TRUE);
  crm_periph_clock_enable(CRM_GPIOB_PERIPH_CLOCK, TRUE);
  crm_periph_clock_enable(CRM_GPIOC_PERIPH_CLOCK, TRUE);
#if ADC_NUM_MUX_INPUTS > 0
  crm_periph_clock_enable(CRM_TMR3_PERIPH_CLOCK, TRUE);
#endif

  // Initialize the ADC peripheral: reset FIRST, then set clock divider!
  // adc_reset(ADC1) resets ADCCOM->cctrl back to ADC_DIV_2, so applying
  // ADC_DIV_6 afterward gives exact in-spec 168 MHz / 6 = 28.000 MHz ADCCLK.
  adc_reset(ADC1);
  adc_clock_div_set(ADC_DIV_6);
  adc_base_default_para_init(&adc_base_struct);
  adc_base_struct.sequence_mode = TRUE;
  adc_base_struct.repeat_mode = FALSE;
  adc_base_struct.data_align = ADC_RIGHT_ALIGNMENT;
  adc_base_struct.ordinary_channel_length =
      ADC_NUM_MUX_INPUTS + ADC_NUM_RAW_INPUTS;
  adc_base_config(ADC1, &adc_base_struct);

#if ADC_NUM_MUX_INPUTS > 0
  analog_build_mux_plans();

  // Configure sample time & analog GPIO mode for all mux input channels
  for (uint32_t i = 0U; i < ADC_NUM_MUX_INPUTS; i++) {
    adc_ordinary_channel_set(ADC1,
                             (adc_channel_select_type)mux_input_channels[i],
                             (uint8_t)(i + 1U), ADC_NUM_SAMPLE_CYCLES);

    gpio_default_para_init(&gpio_init_struct);
    gpio_init_struct.gpio_mode = GPIO_MODE_ANALOG;
    gpio_init_struct.gpio_pull = GPIO_PULL_NONE;
    gpio_init_struct.gpio_pins = channel_pins[mux_input_channels[i]];
    gpio_init(channel_ports[mux_input_channels[i]], &gpio_init_struct);
  }

  // Initialize multiplexer select pins (moderate drive reduces edge ringing/EMI)
  for (uint32_t i = 0U; i < ADC_NUM_MUX_SELECT_PINS; i++) {
    gpio_default_para_init(&gpio_init_struct);
    gpio_init_struct.gpio_pins = mux_select_pins[i];
    gpio_init_struct.gpio_mode = GPIO_MODE_OUTPUT;
    gpio_init_struct.gpio_pull = GPIO_PULL_NONE;
    gpio_init_struct.gpio_drive_strength = GPIO_DRIVE_STRENGTH_MODERATE;
    gpio_init(mux_select_ports[i], &gpio_init_struct);
  }
  analog_set_mux(0U);

  // Configure health-monitor external sense pins: PB0 (CH8) and PA4 (CH4)
  gpio_default_para_init(&gpio_init_struct);
  gpio_init_struct.gpio_mode = GPIO_MODE_ANALOG;
  gpio_init_struct.gpio_pull = GPIO_PULL_NONE;
  gpio_init_struct.gpio_pins = GPIO_PINS_0;
  gpio_init(GPIOB, &gpio_init_struct);
  gpio_init_struct.gpio_pins = GPIO_PINS_4;
  gpio_init(GPIOA, &gpio_init_struct);

  // Use 239.5-cycle sample time (8.55 us @ 28 MHz) on VREFINT, TEMP, PB0, PA4
  ADC1->spt1_bit.cspt17 = ADC_SAMPLETIME_239_5;
  ADC1->spt1_bit.cspt16 = ADC_SAMPLETIME_239_5;
  ADC1->spt2_bit.cspt8 = ADC_SAMPLETIME_239_5;
  ADC1->spt2_bit.cspt4 = ADC_SAMPLETIME_239_5;
#endif

#if ADC_NUM_RAW_INPUTS > 0
  // Configure sample time & analog GPIO mode for raw input channels
  for (uint32_t i = 0U; i < ADC_NUM_RAW_INPUTS; i++) {
    adc_ordinary_channel_set(ADC1,
                             (adc_channel_select_type)raw_input_channels[i],
                             (uint8_t)(ADC_NUM_MUX_INPUTS + i + 1U),
                             ADC_NUM_SAMPLE_CYCLES);

    gpio_default_para_init(&gpio_init_struct);
    gpio_init_struct.gpio_pins = channel_pins[raw_input_channels[i]];
    gpio_init_struct.gpio_mode = GPIO_MODE_ANALOG;
    gpio_init_struct.gpio_pull = GPIO_PULL_NONE;
    gpio_init(channel_ports[raw_input_channels[i]], &gpio_init_struct);
  }
#endif

  // Initialize the DMA peripheral (normal mode for per-mux variable length)
  dma_reset(DMA1_CHANNEL1);
  dma_default_para_init(&dma_init_struct);
#if ADC_NUM_MUX_INPUTS > 0
  dma_init_struct.buffer_size = mux_plans[0].count;
  dma_init_struct.loop_mode_enable = FALSE;
#else
  dma_init_struct.buffer_size = ADC_NUM_RAW_INPUTS;
  dma_init_struct.loop_mode_enable = TRUE;
#endif
  dma_init_struct.direction = DMA_DIR_PERIPHERAL_TO_MEMORY;
  dma_init_struct.memory_base_addr = (uint32_t)(uintptr_t)adc_buffer;
  dma_init_struct.memory_data_width = DMA_MEMORY_DATA_WIDTH_HALFWORD;
  dma_init_struct.memory_inc_enable = TRUE;
  dma_init_struct.peripheral_base_addr = (uint32_t)(uintptr_t)&ADC1->odt;
  dma_init_struct.peripheral_data_width = DMA_PERIPHERAL_DATA_WIDTH_HALFWORD;
  dma_init_struct.peripheral_inc_enable = FALSE;
  dma_init_struct.priority = DMA_PRIORITY_HIGH;
  dma_init(DMA1_CHANNEL1, &dma_init_struct);

  // Configure the DMA multiplexer to use ADC1
  dmamux_enable(DMA1, TRUE);
  dmamux_init(DMA1MUX_CHANNEL1, DMAMUX_DMAREQ_ID_ADC1);
  // Enable DMA transfer complete interrupt
  dma_interrupt_enable(DMA1_CHANNEL1, DMA_FDT_INT, TRUE);

  // Enable ADC DMA mode
  adc_dma_mode_enable(ADC1, TRUE);

#if ADC_NUM_MUX_INPUTS > 0
  // Compute runtime TMR3 ticks from system_core_clock (APB1 timer = SYSCLK = 168 MHz)
  uint32_t settle_ticks =
      (system_core_clock / 1000000UL) * (uint32_t)ADC_SAMPLE_DELAY;
  if (settle_ticks > 0U) {
    settle_ticks -= 1U;
  }
  if (settle_ticks > 65535U) {
    settle_ticks = 65535U;
  }
  tmr3_normal_pr = (uint16_t)settle_ticks;

  uint32_t wake_div = system_core_clock / 1000000UL;
  if (wake_div > 0U) {
    wake_div -= 1U;
  }
  if (wake_div > 65535U) {
    wake_div = 65535U;
  }
  tmr3_wake_div = (uint16_t)wake_div;

  // Initialize TMR3 One-Cycle Mode -> hardware TMR3_TRGOUT on overflow (no TMR3 IRQ!).
  // tmr_base_init() fires a synthetic ovfswtr while ADC1 trigger & ADC1 are still disabled.
  tmr_reset(TMR3);
  tmr_base_init(TMR3, tmr3_normal_pr, 0U);
  tmr_cnt_dir_set(TMR3, TMR_COUNT_UP);
  tmr_one_cycle_mode_enable(TMR3, TRUE);
  tmr_primary_mode_select(TMR3, TMR_PRIMARY_SEL_OVERFLOW);
  TMR3->cval = 0U;
  TMR3->ists = 0U;

  // Arm ADC1 external trigger AFTER TMR3 init so ovfswtr cannot false-trigger ADC1
  adc_ordinary_conversion_trigger_set(ADC1, ADC12_ORDINARY_TRIG_TMR3TRGOUT,
                                      TRUE);

  // Enable internal VREFINT (CH17) & temperature sensor (CH16) BEFORE ADC enable/cal
  adc_tempersensor_vintrv_enable(TRUE);
#else
  adc_ordinary_conversion_trigger_set(ADC1, ADC12_ORDINARY_TRIG_SOFTWARE, TRUE);
#endif

  // Enable the ADC peripheral and calibrate BEFORE enabling scan interrupts
  adc_enable(ADC1, TRUE);
  adc_calibration_init(ADC1);
  while (adc_calibration_init_status_get(ADC1) == SET)
    ;
  adc_calibration_start(ADC1);
  while (adc_calibration_status_get(ADC1) == SET)
    ;

  // Enable DMA1 Channel 1 interrupt (priority 2, below USB HS priority 1).
  // Mux settling triggers ADC1 directly in hardware via TMR3_TRGOUT (zero timer ISR!).
  nvic_irq_enable(DMA1_Channel1_IRQn, 2, 0);
#if ADC_NUM_MUX_INPUTS > 0
  current_mux_channel = 0U;
  in_health_scan = false;
  analog_mode = ANALOG_MODE_ACTIVE;

  // Arm mux 0 plan and trigger via TMR3 one-shot so mux 0 gets a clean 19 us settle
  analog_arm_plan(&mux_plans[0]);
  TMR3->cval = 0U;
  TMR3->ctrl1_bit.tmren = TRUE;
#else
  dma_channel_enable(DMA1_CHANNEL1, TRUE);
  adc_ordinary_software_trigger_enable(ADC1, TRUE);
#endif

  // Wait for the ADC values to be initialized (first full 8-state sweep, ~0.33 ms).
  // Intentionally bounded (100 ms) with NO WDT feed so a stalled ADC/TMR3 path
  // triggers immediate recovery to DuckBread IAP instead of hanging silently.
  const uint32_t init_start = timer_read();
  while (!adc_initialized) {
    if (timer_elapsed(init_start) >= 100U) {
      board_error_handler();
    }
  }
}

void analog_task(void) {}

uint16_t analog_read(uint8_t key) { return adc_values_bank[adc_read_bank][key]; }

const volatile uint16_t *analog_read_bank_ptr(void) {
  const uint8_t bank = adc_read_bank;
  __DMB();
  return adc_values_bank[bank];
}

uint32_t analog_frame_count(void) { return adc_frame_seq; }

void analog_get_health(analog_health_t *out) {
  if (out == NULL) {
    return;
  }

  uint32_t s1 = 0U;
  uint32_t s2 = 0U;
  uint16_t vref = 0U;
  uint16_t temp = 0U;
  uint16_t pb0 = 0U;
  uint16_t pa4 = 0U;
  bool valid = false;
  bool brownout = false;

  do {
    s1 = health_seq;
    if ((s1 & 1U) != 0U) {
      s2 = s1 ^ 1U;
      continue;
    }
    __DMB();
    vref = health_vrefint;
    temp = health_temp;
    pb0 = health_pb0;
    pa4 = health_pa4;
    valid = health_valid;
    brownout = health_brownout;
    __DMB();
    s2 = health_seq;
  } while (s1 != s2);

  const uint16_t vdda_mv =
      (vref > 500U)
          ? (uint16_t)((1200UL * 4095UL + ((uint32_t)vref >> 1U)) /
                       (uint32_t)vref)
          : 3300U;
  int16_t temp_deci_c = 0;
  if (valid) {
    // Official AT32F405 formula: T(°C) = 25 + (V_TS_mV - 490) / 1.69
    // Keep 0.1 mV resolution so deci-°C (0.1 °C) stays accurate without floats.
    const int32_t v_temp_tenth_mv =
        (int32_t)(((uint32_t)temp * (uint32_t)vdda_mv * 10UL + 2047UL) /
                  4095UL);
    temp_deci_c =
        (int16_t)(250 + ((v_temp_tenth_mv - 4900) * 100) / 169);
  }

  out->vdda_mv = vdda_mv;
  out->pb0_adc = pb0;
  out->pa4_adc = pa4;
  out->temp_deci_c = temp_deci_c;
  out->sysclk_mhz = (uint16_t)(system_core_clock / 1000000UL);
  out->brownout_active = (valid && brownout) ? 1U : 0U;
  out->reserved = 13U;
  out->frame_seq = adc_frame_seq;
}

bool analog_is_brownout(void) { return health_valid && health_brownout; }

void analog_set_suspended(bool suspended, bool low_rate_wake) {
#if ADC_NUM_MUX_INPUTS > 0
  if (!adc_initialized) {
    return;
  }

  const analog_power_mode_t target_mode =
      !suspended ? ANALOG_MODE_ACTIVE
                 : (low_rate_wake ? ANALOG_MODE_SUSPEND_WAKE
                                  : ANALOG_MODE_SUSPEND_OFF);
  if (target_mode == analog_mode) {
    return;
  }

  // Mask DMA IRQ and stop new hardware triggers before mutating TMR3/DMA/ADC1
  NVIC_DisableIRQ(DMA1_Channel1_IRQn);
  __DSB();
  __ISB();

  TMR3->ctrl1_bit.tmren = FALSE;
  ADC1->ctrl2_bit.octen = FALSE;

  // If ADC1/DMA was running, allow any already-started sequence (<= 36 us) to
  // drain so leftover DMA requests cannot corrupt the next armed buffer.
  if (DMA1_CHANNEL1->ctrl_bit.chen != 0U && ADC1->ctrl2_bit.adcen != 0U) {
    for (volatile uint32_t w = 0U; w < 4000U; w++) {
      if ((DMA1->sts & DMA1_FDT1_FLAG) != 0UL) {
        break;
      }
    }
  }

  DMA1_CHANNEL1->ctrl_bit.chen = FALSE;
  DMA1->clr = DMA1_GL1_FLAG;
  NVIC_ClearPendingIRQ(DMA1_Channel1_IRQn);

  // Discard any partial write-bank sweep without disturbing adc_read_bank
  current_mux_channel = 0U;
  in_health_scan = false;
  analog_set_mux(0U);

  if (target_mode == ANALOG_MODE_SUSPEND_OFF) {
    adc_tempersensor_vintrv_enable(FALSE);
    adc_enable(ADC1, FALSE);
    analog_mode = ANALOG_MODE_SUSPEND_OFF;
    return;
  }

  if (target_mode == ANALOG_MODE_SUSPEND_WAKE) {
    // 1 MHz tick, 250 ticks = 0.25 ms per mux state -> 2.0 ms full sweep (500 Hz)
    // Cuts PC-sleep keypress wake-up latency 20x vs 25 Hz while keeping ADC duty ~4.4%.
    analog_tmr3_reconfig(249U, tmr3_wake_div);
  } else {
    // Full-speed 19 us mux settling + 28.5-cyc @ 28 MHz -> ~4.0 kHz full-board sweep
    analog_tmr3_reconfig(tmr3_normal_pr, 0U);
  }

  if (ADC1->ctrl2_bit.adcen == 0U) {
    adc_tempersensor_vintrv_enable(TRUE);
    adc_enable(ADC1, TRUE);
  }

  ADC1->ctrl2_bit.octen = TRUE;
  analog_arm_plan(&mux_plans[0]);
  analog_mode = target_mode;
  NVIC_EnableIRQ(DMA1_Channel1_IRQn);

  TMR3->cval = 0U;
  TMR3->ctrl1_bit.tmren = TRUE;
#else
  (void)suspended;
  (void)low_rate_wake;
#endif
}

//--------------------------------------------------------------------+
// Interrupt Handlers
//--------------------------------------------------------------------+

__attribute__((optimize("O2"))) void DMA1_Channel1_IRQHandler(void) {
  if ((DMA1->sts & DMA1_FDT1_FLAG) != 0UL) {
    // Clear DMA1 channel 1 flags directly
    DMA1->clr = DMA1_GL1_FLAG;

#if ADC_NUM_MUX_INPUTS > 0
    if (in_health_scan) {
      const uint16_t vref = adc_buffer[0];
      const uint16_t temp = adc_buffer[1];
      const uint16_t pb0 = adc_buffer[2];
      const uint16_t pa4 = adc_buffer[3];

      // Gate active brownout RGB dimming on internal VREFINT (VDDA ~3.07..3.72 V)
      // plus verified PCB rail sense dividers (nominal PB0 ~2485, PA4 ~3054).
      const bool out_of_range =
          (vref < 1320U || vref > 1600U || pb0 < 2000U || pa4 < 2100U);
      bool next_brownout = health_brownout;
      if (out_of_range) {
        brownout_ok_streak = 0U;
        if (brownout_bad_streak < 3U) {
          brownout_bad_streak++;
        }
        if (brownout_bad_streak >= 3U) {
          next_brownout = true;
        }
      } else {
        brownout_bad_streak = 0U;
        if (brownout_ok_streak < 3U) {
          brownout_ok_streak++;
        }
        if (brownout_ok_streak >= 3U) {
          next_brownout = false;
        }
      }

      health_seq++;
      __DMB();
      health_vrefint = vref;
      health_temp = temp;
      health_pb0 = pb0;
      health_pa4 = pa4;
      health_valid = true;
      health_brownout = next_brownout;
      __DMB();
      health_seq++;

      in_health_scan = false;
      analog_arm_plan(&mux_plans[0]);
      TMR3->cval = 0U;
      TMR3->ctrl1_bit.tmren = TRUE;
      return;
    }

    const analog_mux_plan_t *cur_plan = &mux_plans[current_mux_channel];
    const uint8_t next_mux =
        (uint8_t)((current_mux_channel + 1U) & (ADC_MUX_STATES - 1U));

    // 1. Switch mux pins atomically FIRST so the RC filter starts settling
    //    immediately while we copy the completed readings and arm the next plan.
    analog_set_mux(next_mux);

    // 2. Copy the completed active-only ADC readings into the inactive bank
    volatile uint16_t *dst_bank = adc_values_bank[adc_write_bank];
    for (uint32_t i = 0U; i < cur_plan->count; i++) {
      const uint8_t key = cur_plan->key_idx[i];
      if (key < NUM_KEYS) {
        dst_bank[key] = adc_buffer[i];
      }
    }

    // 3. Advance mux state and publish bank atomically on sweep completion
    current_mux_channel = next_mux;
    if (next_mux == 0U) {
      __DMB();
      adc_read_bank = adc_write_bank;
      adc_write_bank = (uint8_t)(adc_write_bank ^ 1U);
      adc_initialized = true;
      const uint32_t seq = adc_frame_seq + 1U;
      adc_frame_seq = seq;

      // Run decimated 4-channel health scan once at boot and every 512 sweeps (~7.9 Hz)
      if (analog_mode == ANALOG_MODE_ACTIVE &&
          ((seq & 0x1FFU) == 0U || !health_valid)) {
        in_health_scan = true;
        analog_arm_plan(&health_plan);
        TMR3->cval = 0U;
        TMR3->ctrl1_bit.tmren = TRUE;
        return;
      }
    }

    // 4. Arm DMA1 + ADC1 active-only sequence and start hardware TMR3 one-shot
    analog_arm_plan(&mux_plans[next_mux]);
    TMR3->cval = 0U;
    TMR3->ctrl1_bit.tmren = TRUE;
#else
    volatile uint16_t *dst_bank = adc_values_bank[adc_write_bank];
    for (uint32_t i = 0U; i < ADC_NUM_RAW_INPUTS; i++) {
      const uint16_t key = raw_input_vector[i];
      if (key > 0U && key <= NUM_KEYS)
        dst_bank[key - 1U] = adc_buffer[i];
    }
    __DMB();
    adc_read_bank = adc_write_bank;
    adc_write_bank = (uint8_t)(adc_write_bank ^ 1U);
    adc_initialized = true;
    adc_frame_seq++;
    adc_ordinary_software_trigger_enable(ADC1, TRUE);
#endif
  }
}
