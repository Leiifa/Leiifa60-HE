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
// skips unconnected/floating mux slots (eliminating floating charge injection
// and saving ~15% ADC time so we can run 28.5-cycle sampling at ~7.9 kHz!).
typedef struct {
  uint32_t osq1;
  uint32_t osq2;
  uint32_t osq3;
  uint8_t count;
  uint8_t key_idx[ADC_NUM_MUX_INPUTS + ADC_NUM_RAW_INPUTS];
} analog_mux_plan_t;

static analog_mux_plan_t mux_plans[ADC_MUX_STATES];
static gpio_type *mux_atomic_port = NULL;
static uint32_t mux_scr_table[ADC_MUX_STATES];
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

// Set to true when `adc_values` is filled for the first time
static volatile bool adc_initialized = false;
// Monotonic counter incremented on every completed full-board ADC sweep
static volatile uint32_t adc_frame_seq = 0U;
// Buffer for DMA transfer
__attribute__((aligned(8))) static volatile uint16_t
    adc_buffer[ADC_NUM_MUX_INPUTS + ADC_NUM_RAW_INPUTS];
// ADC values for each key
static volatile uint16_t adc_values[NUM_KEYS];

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

    uint8_t channels[ADC_NUM_MUX_INPUTS + ADC_NUM_RAW_INPUTS];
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
  DMA1_CHANNEL1->maddr = (uint32_t)adc_buffer;
  DMA1_CHANNEL1->ctrl_bit.chen = TRUE;
  ADC1->osq1 = plan->osq1;
  ADC1->osq2 = plan->osq2;
  ADC1->osq3 = plan->osq3;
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
  crm_periph_clock_enable(CRM_TMR6_PERIPH_CLOCK, TRUE);
#endif

  // Initialize the ADC peripheral (216 MHz / 8 = 27.0 MHz <= 28 MHz in-spec)
  adc_clock_div_set(ADC_DIV_8);
  adc_reset(ADC1);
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

  // Initialize multiplexer select pins and drive initial state 0 atomically
  for (uint32_t i = 0U; i < ADC_NUM_MUX_SELECT_PINS; i++) {
    gpio_default_para_init(&gpio_init_struct);
    gpio_init_struct.gpio_pins = mux_select_pins[i];
    gpio_init_struct.gpio_mode = GPIO_MODE_OUTPUT;
    gpio_init_struct.gpio_pull = GPIO_PULL_NONE;
    gpio_init_struct.gpio_drive_strength = GPIO_DRIVE_STRENGTH_STRONGER;
    gpio_init(mux_select_ports[i], &gpio_init_struct);
  }
  analog_set_mux(0U);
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

  // Configure the ADC trigger source as software
  adc_ordinary_conversion_trigger_set(ADC1, ADC12_ORDINARY_TRIG_SOFTWARE, TRUE);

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
  dma_init_struct.memory_base_addr = (uint32_t)adc_buffer;
  dma_init_struct.memory_data_width = DMA_MEMORY_DATA_WIDTH_HALFWORD;
  dma_init_struct.memory_inc_enable = TRUE;
  dma_init_struct.peripheral_base_addr = (uint32_t)&ADC1->odt;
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
  // Initialize TMR6 mux-settling delay timer; clear the synthetic OVF flag
  // raised by tmr_base_init()'s ovfswtr BEFORE enabling TMR6_GLOBAL_IRQn!
  tmr_base_init(TMR6, (F_CPU / 1000000U) * ADC_SAMPLE_DELAY - 1U, 0U);
  tmr_cnt_dir_set(TMR6, TMR_COUNT_UP);
  tmr_counter_value_set(TMR6, 0U);
  tmr_flag_clear(TMR6, TMR_OVF_FLAG);
  tmr_interrupt_enable(TMR6, TMR_OVF_INT, TRUE);
#endif

  // Enable the ADC peripheral and calibrate BEFORE enabling scan interrupts
  adc_enable(ADC1, TRUE);
  adc_calibration_init(ADC1);
  while (adc_calibration_init_status_get(ADC1) == SET)
    ;
  adc_calibration_start(ADC1);
  while (adc_calibration_status_get(ADC1) == SET)
    ;

  // Enable interrupts:
  // - TMR6_GLOBAL_IRQn @ priority 0 (~150 ns ISR): guarantees exact deterministic
  //   RC settling delay with zero USB-IRQ preemption spikes!
  // - OTGHS_IRQn @ priority 1: USB HS 8 kHz never stalled (>150 ns / 125 us = 0.1%).
  // - DMA1_Channel1_IRQn @ priority 2: copies samples & starts TMR6 cleanly.
  nvic_irq_enable(DMA1_Channel1_IRQn, 2, 0);
#if ADC_NUM_MUX_INPUTS > 0
  nvic_irq_enable(TMR6_GLOBAL_IRQn, 0, 0);

  // Arm mux 0 plan and trigger via TMR6 so mux 0 also gets a clean settle
  analog_arm_plan(&mux_plans[0]);
  TMR6->cval = 0U;
  tmr_counter_enable(TMR6, TRUE);
#else
  dma_channel_enable(DMA1_CHANNEL1, TRUE);
  adc_ordinary_software_trigger_enable(ADC1, TRUE);
#endif

  // Wait for the ADC values to be initialized (first full 8-state sweep)
  while (!adc_initialized) {
#if defined(MAD60HE_V2_SAFE_BOOT)
    board_watchdog_feed();
#endif
  }
}

void analog_task(void) {}

uint16_t analog_read(uint8_t key) { return adc_values[key]; }

uint32_t analog_frame_count(void) { return adc_frame_seq; }

//--------------------------------------------------------------------+
// Interrupt Handlers
//--------------------------------------------------------------------+

void DMA1_Channel1_IRQHandler(void) {
#if ADC_NUM_MUX_INPUTS > 0
  static uint8_t current_mux_channel = 0U;
#endif

  if (dma_interrupt_flag_get(DMA1_FDT1_FLAG) == SET) {
    // Clear DMA1 channel 1 flags cleanly
    dma_flag_clear(DMA1_GL1_FLAG);

#if ADC_NUM_MUX_INPUTS > 0
    const analog_mux_plan_t *cur_plan = &mux_plans[current_mux_channel];
    const uint8_t next_mux =
        (uint8_t)((current_mux_channel + 1U) & (ADC_MUX_STATES - 1U));

    // 1. Switch mux pins atomically FIRST so the RC filter starts settling
    //    immediately while we copy the completed readings and arm the next plan.
    analog_set_mux(next_mux);

    // 2. Copy the completed active-only ADC readings into `adc_values`
    for (uint32_t i = 0U; i < cur_plan->count; i++) {
      const uint8_t key = cur_plan->key_idx[i];
      if (key < NUM_KEYS) {
        adc_values[key] = adc_buffer[i];
      }
    }

    // 3. Advance mux state and mark frame completion when all 8 states finish
    current_mux_channel = next_mux;
    if (next_mux == 0U) {
      adc_initialized = true;
      adc_frame_seq++;
    }

    // 4. Arm DMA1 + ADC1 active-only sequence BEFORE starting priority-0 TMR6
    //    so TMR6_GLOBAL_IRQHandler can never preempt before DMA/OSQ are armed!
    analog_arm_plan(&mux_plans[next_mux]);
    TMR6->cval = 0U;
    TMR6->ctrl1_bit.tmren = TRUE;
#else
    for (uint32_t i = 0U; i < ADC_NUM_RAW_INPUTS; i++) {
      const uint16_t key = raw_input_vector[i];
      if (key > 0U && key <= NUM_KEYS)
        adc_values[key - 1U] = adc_buffer[i];
    }
    adc_initialized = true;
    adc_frame_seq++;
    adc_ordinary_software_trigger_enable(ADC1, TRUE);
#endif
  }
}

#if ADC_NUM_MUX_INPUTS > 0
void TMR6_GLOBAL_IRQHandler(void) {
  if (tmr_interrupt_flag_get(TMR6, TMR_OVF_INT) == SET) {
    // Clear the timer overflow flag and stop the one-shot settling timer
    tmr_flag_clear(TMR6, TMR_OVF_INT);
    TMR6->ctrl1_bit.tmren = FALSE;
    // Start the armed ADC1 sequence conversion
    adc_ordinary_software_trigger_enable(ADC1, TRUE);
  }
}
#endif
