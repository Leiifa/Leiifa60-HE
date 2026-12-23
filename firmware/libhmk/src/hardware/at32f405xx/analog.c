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
#include "perf_config.h"
#if defined(MAD60HE_V2_RGB_ENABLED) && MAD60HE_V2_RGB_ENABLED
#include "rgb_engine.h"
#endif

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

// Precomputed active-only ADC sequence for each mux state (or priority plan).
typedef struct {
  uint32_t osq1;
  uint32_t osq2;
  uint32_t osq3;
  uint8_t count;
  uint8_t mux_state;
  uint8_t key_idx[ADC_DMA_BUF_LEN];
} analog_mux_plan_t;

typedef enum {
  ANALOG_MODE_ACTIVE = 0,
  ANALOG_MODE_SUSPEND_WAKE,
  ANALOG_MODE_SUSPEND_OFF,
} analog_power_mode_t;

static analog_mux_plan_t mux_plans[ADC_MUX_STATES];
static analog_mux_plan_t prio_plans[ADC_MUX_STATES];
static volatile uint8_t active_prio_count = 0U;
static uint8_t cur_prio_step = 0U;
static bool in_prio_phase = false;
static volatile uint8_t prio_ready_mask = 0U;
static volatile uint8_t mux_ready_mask = 0U;

// Bug #6: Split health scan into 1 channel per 1024 sweeps (4096 in Tachyon)
static analog_mux_plan_t health_ch_plans[4];
static uint8_t health_ch_idx = 0U;
static uint8_t health_init_mask = 0U;
static bool health_tachyon_cache = false;

#if defined(MAD60HE_V2_SAFE_BOOT) && (ADC_NUM_MUX_SELECT_PINS == 3)
// Compile-time atomic GPIOB->scr table for B3, B4, B5 (zero branch, leaf ISR).
#define MAD60_MUX_PIN_MASK (GPIO_PINS_3 | GPIO_PINS_4 | GPIO_PINS_5)
#define MAD60_MUX_SET_BITS(m)                                                  \
  ((((m) & 1U) ? GPIO_PINS_3 : 0U) | (((m) & 2U) ? GPIO_PINS_4 : 0U) |         \
   (((m) & 4U) ? GPIO_PINS_5 : 0U))
#define MAD60_MUX_SCR(m)                                                       \
  ((((uint32_t)MAD60_MUX_PIN_MASK & ~(uint32_t)MAD60_MUX_SET_BITS(m)) << 16U) |\
   (uint32_t)MAD60_MUX_SET_BITS(m))

static const uint32_t mux_scr_table[ADC_MUX_STATES] = {
    MAD60_MUX_SCR(0U), MAD60_MUX_SCR(1U), MAD60_MUX_SCR(2U), MAD60_MUX_SCR(3U),
    MAD60_MUX_SCR(4U), MAD60_MUX_SCR(5U), MAD60_MUX_SCR(6U), MAD60_MUX_SCR(7U),
};
#else
static gpio_type *mux_atomic_port = NULL;
static uint32_t mux_scr_table[ADC_MUX_STATES];
#endif

static uint8_t current_bg_mux = 0U;
static bool in_health_scan = false;
static bool discard_first_frame = false;
static uint16_t tmr3_normal_pr = 0U;
static uint16_t tmr3_wake_div = 0U;
static volatile analog_power_mode_t analog_mode = ANALOG_MODE_ACTIVE;

static uint8_t brownout_bad_streak = 0U;
static uint8_t brownout_ok_streak = 0U;
#endif

#if ADC_NUM_RAW_INPUTS > 0
static const uint8_t raw_input_channels[] = ADC_RAW_INPUT_CHANNELS;

_Static_assert(M_ARRAY_SIZE(raw_input_channels) == ADC_NUM_RAW_INPUTS,
               "Invalid number of ADC raw inputs");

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
// Buffer for DMA transfer (maddr programmed once in analog_init)
__attribute__((aligned(8))) static volatile uint16_t
    adc_buffer[ADC_DMA_BUF_LEN];
// Single aligned live reading bank for atomic 16-bit per-mux immediate publish
static volatile uint16_t adc_live_values[NUM_KEYS];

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
#if !(defined(MAD60HE_V2_SAFE_BOOT) && (ADC_NUM_MUX_SELECT_PINS == 3))
  bool same_port = true;
  for (uint32_t i = 1U; i < ADC_NUM_MUX_SELECT_PINS; i++) {
    if (mux_select_ports[i] != mux_select_ports[0]) {
      same_port = false;
      break;
    }
  }
  mux_atomic_port = same_port ? mux_select_ports[0] : NULL;
#endif

  for (uint32_t m = 0U; m < ADC_MUX_STATES; m++) {
#if !(defined(MAD60HE_V2_SAFE_BOOT) && (ADC_NUM_MUX_SELECT_PINS == 3))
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
#endif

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
    mux_plans[m].mux_state = (uint8_t)m;
    mux_plans[m].count = n;
    if (n == 0U) {
      channels[0] = mux_input_channels[0];
      analog_pack_osq(channels, 1U, &mux_plans[m].osq1, &mux_plans[m].osq2,
                      &mux_plans[m].osq3);
    } else {
      analog_pack_osq(channels, n, &mux_plans[m].osq1, &mux_plans[m].osq2,
                      &mux_plans[m].osq3);
    }
  }

  // Precompute 4 single-channel health plans: VREFINT (17), TEMP (16), PB0 (8), PA4 (4)
  static const uint8_t health_channels[4] = {
      (uint8_t)ADC_CHANNEL_17,
      (uint8_t)ADC_CHANNEL_16,
      (uint8_t)ADC_CHANNEL_8,
      (uint8_t)ADC_CHANNEL_4,
  };
  for (uint32_t i = 0U; i < 4U; i++) {
    health_ch_plans[i].count = 1U;
    health_ch_plans[i].mux_state = 0U;
    health_ch_plans[i].key_idx[0] = 0U;
    analog_pack_osq(&health_channels[i], 1U, &health_ch_plans[i].osq1,
                    &health_ch_plans[i].osq2, &health_ch_plans[i].osq3);
  }
}

static uint8_t analog_build_prio_plans_locked(uint64_t prio_mask) {
  if (prio_mask == 0ULL) {
    return 0U;
  }

  uint8_t pcount = 0U;
  for (uint32_t m = 0U; m < ADC_MUX_STATES; m++) {
    uint8_t channels[ADC_DMA_BUF_LEN];
    uint8_t n = 0U;
    for (uint32_t i = 0U; i < ADC_NUM_MUX_INPUTS; i++) {
      const uint16_t key = mux_input_matrix[m][i];
      if (key > 0U && key <= NUM_KEYS) {
        const uint8_t kidx = (uint8_t)(key - 1U);
        if (((prio_mask >> kidx) & 1ULL) != 0ULL) {
          channels[n] = mux_input_channels[i];
          prio_plans[pcount].key_idx[n] = kidx;
          n++;
        }
      }
    }
    if (n > 0U) {
      prio_plans[pcount].mux_state = (uint8_t)m;
      prio_plans[pcount].count = n;
      analog_pack_osq(channels, n, &prio_plans[pcount].osq1,
                      &prio_plans[pcount].osq2, &prio_plans[pcount].osq3);
      pcount++;
    }
  }
  return pcount;
}

__attribute__((always_inline)) static inline void
analog_set_mux(uint8_t state) {
#if defined(MAD60HE_V2_SAFE_BOOT) && (ADC_NUM_MUX_SELECT_PINS == 3)
  GPIOB->scr = mux_scr_table[state];
#else
  if (mux_atomic_port != NULL) {
    mux_atomic_port->scr = mux_scr_table[state];
  } else {
    for (uint32_t i = 0U; i < ADC_NUM_MUX_SELECT_PINS; i++) {
      gpio_bits_write(mux_select_ports[i], mux_select_pins[i],
                      (confirm_state)(((uint32_t)state >> i) & 1U));
    }
  }
#endif
}

__attribute__((always_inline)) static inline void
analog_arm_plan(const analog_mux_plan_t *plan) {
  DMA1_CHANNEL1->ctrl_bit.chen = FALSE;
  DMA1_CHANNEL1->dtcnt = (plan->count > 0U) ? plan->count : 1U;
  DMA1_CHANNEL1->maddr = (uint32_t)(uintptr_t)adc_buffer;
  DMA1_CHANNEL1->ctrl_bit.chen = TRUE;
  ADC1->osq1 = plan->osq1;
  ADC1->osq2 = plan->osq2;
  ADC1->osq3 = plan->osq3;
}

static void analog_tmr3_reconfig(uint16_t pr, uint16_t div) {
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

/* Bug #4: AT32F405 ADC t_STAB wait (~15-16 us) after enabling ADC1 */
static void analog_wait_tstab_15us(void) {
  const uint32_t loops = (system_core_clock / 1000000UL) * 4UL; /* ~16 us */
  for (volatile uint32_t i = 0U; i < loops; i++) {
    __NOP();
  }
}

/* Cold health-channel completion helper (kept out of ISR hot path) */
__attribute__((noinline)) static void analog_health_finish(void) {
  const uint16_t sample = adc_buffer[0];
  const uint8_t ch = health_ch_idx;

  health_seq++;
  __DMB();
  switch (ch) {
  case 0U:
    health_vrefint = sample;
    break;
  case 1U:
    health_temp = sample;
    break;
  case 2U:
    health_pb0 = sample;
    break;
  case 3U:
    health_pa4 = sample;
    break;
  default:
    break;
  }
  health_init_mask |= (uint8_t)(1U << ch);
  if (health_init_mask == 0x0FU) {
    health_valid = true;
    const uint16_t vref = health_vrefint;
    const uint16_t pb0 = health_pb0;
    const uint16_t pa4 = health_pa4;
    const bool out_of_range =
        (vref < 1320U || vref > 1600U || pb0 < 2000U || pa4 < 2100U);
    if (out_of_range) {
      brownout_ok_streak = 0U;
      if (brownout_bad_streak < 3U) {
        brownout_bad_streak++;
      }
      if (brownout_bad_streak >= 3U) {
        health_brownout = true;
      }
    } else {
      brownout_bad_streak = 0U;
      if (brownout_ok_streak < 3U) {
        brownout_ok_streak++;
      }
      if (brownout_ok_streak >= 3U) {
        health_brownout = false;
      }
    }
  }
  __DMB();
  health_seq++;

  health_ch_idx = (uint8_t)((ch + 1U) & 3U);
  in_health_scan = false;

  const analog_mux_plan_t *const resume_plan = &mux_plans[current_bg_mux];
  analog_set_mux(resume_plan->mux_state);
  analog_arm_plan(resume_plan);
  TMR3->cval = 0U;
  TMR3->ctrl1_bit.tmren = TRUE;
}
#endif

void analog_init(void) {
  crm_periph_clock_enable(CRM_ADC1_PERIPH_CLOCK, TRUE);
  crm_periph_clock_enable(CRM_DMA1_PERIPH_CLOCK, TRUE);
  crm_periph_clock_enable(CRM_GPIOA_PERIPH_CLOCK, TRUE);
  crm_periph_clock_enable(CRM_GPIOB_PERIPH_CLOCK, TRUE);
  crm_periph_clock_enable(CRM_GPIOC_PERIPH_CLOCK, TRUE);
#if ADC_NUM_MUX_INPUTS > 0
  crm_periph_clock_enable(CRM_TMR3_PERIPH_CLOCK, TRUE);
#endif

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

  for (uint32_t i = 0U; i < ADC_NUM_MUX_SELECT_PINS; i++) {
    gpio_default_para_init(&gpio_init_struct);
    gpio_init_struct.gpio_pins = mux_select_pins[i];
    gpio_init_struct.gpio_mode = GPIO_MODE_OUTPUT;
    gpio_init_struct.gpio_pull = GPIO_PULL_NONE;
    gpio_init_struct.gpio_drive_strength = GPIO_DRIVE_STRENGTH_MODERATE;
    gpio_init(mux_select_ports[i], &gpio_init_struct);
  }
  analog_set_mux(0U);

  gpio_default_para_init(&gpio_init_struct);
  gpio_init_struct.gpio_mode = GPIO_MODE_ANALOG;
  gpio_init_struct.gpio_pull = GPIO_PULL_NONE;
  gpio_init_struct.gpio_pins = GPIO_PINS_0;
  gpio_init(GPIOB, &gpio_init_struct);
  gpio_init_struct.gpio_pins = GPIO_PINS_4;
  gpio_init(GPIOA, &gpio_init_struct);

  ADC1->spt1_bit.cspt17 = ADC_SAMPLETIME_239_5;
  ADC1->spt1_bit.cspt16 = ADC_SAMPLETIME_239_5;
  ADC1->spt2_bit.cspt8 = ADC_SAMPLETIME_239_5;
  ADC1->spt2_bit.cspt4 = ADC_SAMPLETIME_239_5;
#endif

#if ADC_NUM_RAW_INPUTS > 0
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

  // Initialize DMA1_CHANNEL1 (maddr set ONCE here; never rewritten in hot ISR!)
  dma_reset(DMA1_CHANNEL1);
  dma_default_para_init(&dma_init_struct);
#if ADC_NUM_MUX_INPUTS > 0
  dma_init_struct.buffer_size =
      (mux_plans[0].count > 0U) ? mux_plans[0].count : 1U;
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

  dmamux_enable(DMA1, TRUE);
  dmamux_init(DMA1MUX_CHANNEL1, DMAMUX_DMAREQ_ID_ADC1);
  dma_interrupt_enable(DMA1_CHANNEL1, DMA_FDT_INT, TRUE);

  adc_dma_mode_enable(ADC1, TRUE);

#if ADC_NUM_MUX_INPUTS > 0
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

  tmr_reset(TMR3);
  tmr_base_init(TMR3, tmr3_normal_pr, 0U);
  tmr_cnt_dir_set(TMR3, TMR_COUNT_UP);
  tmr_one_cycle_mode_enable(TMR3, TRUE);
  tmr_primary_mode_select(TMR3, TMR_PRIMARY_SEL_OVERFLOW);
  TMR3->cval = 0U;
  TMR3->ists = 0U;

  adc_ordinary_conversion_trigger_set(ADC1, ADC12_ORDINARY_TRIG_TMR3TRGOUT,
                                      TRUE);
  adc_tempersensor_vintrv_enable(TRUE);
#else
  adc_ordinary_conversion_trigger_set(ADC1, ADC12_ORDINARY_TRIG_SOFTWARE, TRUE);
#endif

  // Enable ADC1, wait t_STAB (~15 us) per Bug #4, then calibrate.
  adc_enable(ADC1, TRUE);
#if ADC_NUM_MUX_INPUTS > 0
  analog_wait_tstab_15us();
#endif
  adc_calibration_init(ADC1);
  while (adc_calibration_init_status_get(ADC1) == SET)
    ;
  adc_calibration_start(ADC1);
  while (adc_calibration_status_get(ADC1) == SET)
    ;

  nvic_irq_enable(DMA1_Channel1_IRQn, 2, 0);
#if ADC_NUM_MUX_INPUTS > 0
  current_bg_mux = 0U;
  cur_prio_step = 0U;
  in_prio_phase = false;
  in_health_scan = false;
  discard_first_frame = false;
  health_ch_idx = 0U;
  health_init_mask = 0U;
  health_tachyon_cache = false;
  mux_ready_mask = 0U;
  prio_ready_mask = 0U;
  active_prio_count = 0U;
  analog_mode = ANALOG_MODE_ACTIVE;

  analog_arm_plan(&mux_plans[0]);
  TMR3->cval = 0U;
  TMR3->ctrl1_bit.tmren = TRUE;
#else
  dma_channel_enable(DMA1_CHANNEL1, TRUE);
  adc_ordinary_software_trigger_enable(ADC1, TRUE);
#endif

  const uint32_t init_start = timer_read();
  while (!adc_initialized) {
    if (timer_elapsed(init_start) >= 100U) {
      board_error_handler();
    }
  }
}

void analog_task(void) {}

uint16_t analog_read(uint8_t key) { return adc_live_values[key]; }

const volatile uint16_t *analog_read_bank_ptr(void) { return adc_live_values; }

uint8_t analog_take_ready_mux_mask(void) {
#if ADC_NUM_MUX_INPUTS > 0
  const uint32_t primask = __get_PRIMASK();
  __disable_irq();
  const uint8_t mask = mux_ready_mask;
  mux_ready_mask = 0U;
  if (primask == 0U) {
    __enable_irq();
  }
  return mask;
#else
  return 0U;
#endif
}

bool analog_has_ready_data(void) {
#if ADC_NUM_MUX_INPUTS > 0
  return (mux_ready_mask != 0U) || (prio_ready_mask != 0U);
#else
  return false;
#endif
}

uint8_t analog_take_ready_prio_mask(void) {
#if ADC_NUM_MUX_INPUTS > 0
  if (prio_ready_mask == 0U) {
    return 0U;
  }
  const uint32_t primask = __get_PRIMASK();
  __disable_irq();
  const uint8_t mask = prio_ready_mask;
  prio_ready_mask = 0U;
  if (primask == 0U) {
    __enable_irq();
  }
  return mask;
#else
  return 0U;
#endif
}

const uint8_t *analog_mux_keys(uint8_t mux_state, uint8_t *count_out) {
#if ADC_NUM_MUX_INPUTS > 0
  if (mux_state >= ADC_MUX_STATES) {
    *count_out = 0U;
    return NULL;
  }
  *count_out = mux_plans[mux_state].count;
  return mux_plans[mux_state].key_idx;
#else
  (void)mux_state;
  *count_out = 0U;
  return NULL;
#endif
}

const uint8_t *analog_prio_plan_keys(uint8_t step, uint8_t *count_out) {
#if ADC_NUM_MUX_INPUTS > 0
  if (step >= active_prio_count) {
    *count_out = 0U;
    return NULL;
  }
  *count_out = prio_plans[step].count;
  return prio_plans[step].key_idx;
#else
  (void)step;
  *count_out = 0U;
  return NULL;
#endif
}

void analog_refresh_scan_plan(void) {
#if ADC_NUM_MUX_INPUTS > 0
  if (!adc_initialized) {
    return;
  }

#if defined(MAD60HE_V2_RGB_ENABLED) && MAD60HE_V2_RGB_ENABLED
  const bool tachyon_on = rgb_is_tachyon_active();
#else
  const bool tachyon_on = false;
#endif
  const bool want_hyper = (analog_mode == ANALOG_MODE_ACTIVE) && tachyon_on &&
                          perf_config_hyper_tachyon() &&
                          (perf_config_priority_mask() != 0ULL);
  const uint64_t prio_mask = want_hyper ? perf_config_priority_mask() : 0ULL;

  // Mask DMA IRQ and drain any in-flight conversion before mutating plans.
  NVIC_DisableIRQ(DMA1_Channel1_IRQn);
  __DSB();
  __ISB();

  const bool was_running =
      (analog_mode != ANALOG_MODE_SUSPEND_OFF) && (ADC1->ctrl2_bit.adcen != 0U);
  if (was_running) {
    TMR3->ctrl1_bit.tmren = FALSE;
    ADC1->ctrl2_bit.octen = FALSE;
    if (DMA1_CHANNEL1->ctrl_bit.chen != 0U) {
      for (volatile uint32_t w = 0U; w < 4000U; w++) {
        if ((DMA1->sts & DMA1_FDT1_FLAG) != 0UL) {
          break;
        }
      }
    }
    DMA1_CHANNEL1->ctrl_bit.chen = FALSE;
    DMA1->clr = DMA1_GL1_FLAG;
    NVIC_ClearPendingIRQ(DMA1_Channel1_IRQn);
  }

  health_tachyon_cache = tachyon_on;
  active_prio_count = analog_build_prio_plans_locked(prio_mask);
  cur_prio_step = 0U;
  in_prio_phase = false;
  in_health_scan = false;
  prio_ready_mask = 0U;

  if (was_running) {
    current_bg_mux = 0U;
    analog_set_mux(0U);
    ADC1->ctrl2_bit.octen = TRUE;
    analog_arm_plan(&mux_plans[0]);
    NVIC_EnableIRQ(DMA1_Channel1_IRQn);
    TMR3->cval = 0U;
    TMR3->ctrl1_bit.tmren = TRUE;
  }
#endif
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
    const int32_t v_temp_tenth_mv =
        (int32_t)(((uint32_t)temp * (uint32_t)vdda_mv * 10UL + 2047UL) /
                  4095UL);
    temp_deci_c = (int16_t)(250 + ((v_temp_tenth_mv - 4900) * 100) / 169);
  }

  out->vdda_mv = vdda_mv;
  out->pb0_adc = pb0;
  out->pa4_adc = pa4;
  out->temp_deci_c = temp_deci_c;
  out->sysclk_mhz = (uint16_t)(system_core_clock / 1000000UL);
  out->brownout_active = (valid && brownout) ? 1U : 0U;
  out->reserved = 14U; /* LeiifaMLv2 v2.14 */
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

  NVIC_DisableIRQ(DMA1_Channel1_IRQn);
  __DSB();
  __ISB();

  TMR3->ctrl1_bit.tmren = FALSE;
  ADC1->ctrl2_bit.octen = FALSE;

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

  current_bg_mux = 0U;
  cur_prio_step = 0U;
  in_prio_phase = false;
  in_health_scan = false;
  prio_ready_mask = 0U;
  mux_ready_mask = 0U;
  analog_set_mux(0U);

  if (target_mode == ANALOG_MODE_SUSPEND_OFF) {
    adc_tempersensor_vintrv_enable(FALSE);
    adc_enable(ADC1, FALSE);
    analog_mode = ANALOG_MODE_SUSPEND_OFF;
    return;
  }

  if (target_mode == ANALOG_MODE_SUSPEND_WAKE) {
    analog_tmr3_reconfig(249U, tmr3_wake_div);
    active_prio_count = 0U;
  } else {
    analog_tmr3_reconfig(tmr3_normal_pr, 0U);
#if defined(MAD60HE_V2_RGB_ENABLED) && MAD60HE_V2_RGB_ENABLED
    const bool tachyon_on = rgb_is_tachyon_active();
#else
    const bool tachyon_on = false;
#endif
    health_tachyon_cache = tachyon_on;
    const uint64_t prio_mask =
        (tachyon_on && perf_config_hyper_tachyon())
            ? perf_config_priority_mask()
            : 0ULL;
    active_prio_count = analog_build_prio_plans_locked(prio_mask);
  }

  // Bug #4: wait ~15 us t_STAB after waking ADC1 from SUSPEND_OFF and discard
  // the first post-wake frame before publishing readings.
  if (ADC1->ctrl2_bit.adcen == 0U) {
    adc_tempersensor_vintrv_enable(TRUE);
    adc_enable(ADC1, TRUE);
    analog_wait_tstab_15us();
    discard_first_frame = true;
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
// Interrupt Handlers (Tier 0: SRAM .ramfunc + leaf hot path)
//--------------------------------------------------------------------+

__attribute__((section(".ramfunc"), optimize("O2"))) void
DMA1_Channel1_IRQHandler(void) {
  if ((DMA1->sts & DMA1_FDT1_FLAG) == 0UL) {
    return;
  }
  DMA1->clr = DMA1_GL1_FLAG;

#if ADC_NUM_MUX_INPUTS > 0
  if (__builtin_expect(in_health_scan, 0)) {
    analog_health_finish();
    return;
  }

  if (__builtin_expect(in_prio_phase, 0)) {
    const analog_mux_plan_t *const cur_plan = &prio_plans[cur_prio_step];
    const uint8_t next_step = (uint8_t)(cur_prio_step + 1U);
    const bool next_is_bg = (next_step >= active_prio_count);
    const analog_mux_plan_t *const next_plan =
        next_is_bg ? &mux_plans[current_bg_mux] : &prio_plans[next_step];

    // Switch mux atomically FIRST so RC settling overlaps copy
    analog_set_mux(next_plan->mux_state);

    for (uint32_t i = 0U; i < cur_plan->count; i++) {
      adc_live_values[cur_plan->key_idx[i]] = adc_buffer[i];
    }
    prio_ready_mask |= (uint8_t)(1U << cur_prio_step);

    if (next_is_bg) {
      in_prio_phase = false;
      cur_prio_step = 0U;
    } else {
      cur_prio_step = next_step;
    }

    analog_arm_plan(next_plan);
    TMR3->cval = 0U;
    TMR3->ctrl1_bit.tmren = TRUE;
    return;
  }

  const uint8_t cur_mux = current_bg_mux;
  const analog_mux_plan_t *const cur_plan = &mux_plans[cur_mux];
  const uint8_t next_bg = (uint8_t)((cur_mux + 1U) & (ADC_MUX_STATES - 1U));
  const uint8_t prio_cnt = active_prio_count;
  const bool enter_prio = (prio_cnt != 0U) && !discard_first_frame;
  const analog_mux_plan_t *const next_plan =
      enter_prio ? &prio_plans[0] : &mux_plans[next_bg];

  // 1. Switch mux pins atomically FIRST (single GPIOB->scr store)
  analog_set_mux(next_plan->mux_state);

  // 2. Immediately publish this mux group's readings (zero key < NUM_KEYS check)
  if (__builtin_expect(!discard_first_frame, 1)) {
    for (uint32_t i = 0U; i < cur_plan->count; i++) {
      adc_live_values[cur_plan->key_idx[i]] = adc_buffer[i];
    }
    mux_ready_mask |= (uint8_t)(1U << cur_mux);
  }

  // 3. Advance background mux state; handle full-board sweep completion
  current_bg_mux = next_bg;
  if (next_bg == 0U) {
    if (__builtin_expect(discard_first_frame, 0)) {
      discard_first_frame = false;
    } else {
      adc_initialized = true;
      const uint32_t seq = adc_frame_seq + 1U;
      adc_frame_seq = seq;

      // Bug #6: 1 health channel at boot (first 4 sweeps), then 1 per 1024
      // sweeps normal / 1 per 4096 sweeps in Tachyon Mode.
      const uint32_t health_mask = health_tachyon_cache ? 0xFFFU : 0x3FFU;
      if (__builtin_expect(
              analog_mode == ANALOG_MODE_ACTIVE &&
                  (!health_valid || (seq & health_mask) == 0U),
              0)) {
        in_health_scan = true;
        analog_arm_plan(&health_ch_plans[health_ch_idx]);
        TMR3->cval = 0U;
        TMR3->ctrl1_bit.tmren = TRUE;
        return;
      }
    }
  }

  // 4. Interleave Hyper-Tachyon priority plans after each background mux state
  if (enter_prio) {
    in_prio_phase = true;
    cur_prio_step = 0U;
  }

  // 5. Arm next DMA1 + ADC1 plan (no redundant maddr write) and start TMR3
  analog_arm_plan(next_plan);
  TMR3->cval = 0U;
  TMR3->ctrl1_bit.tmren = TRUE;
#else
  for (uint32_t i = 0U; i < ADC_NUM_RAW_INPUTS; i++) {
    const uint16_t key = raw_input_vector[i];
    if (key > 0U && key <= NUM_KEYS)
      adc_live_values[key - 1U] = adc_buffer[i];
  }
  adc_initialized = true;
  adc_frame_seq++;
  adc_ordinary_software_trigger_enable(ADC1, TRUE);
#endif
}
