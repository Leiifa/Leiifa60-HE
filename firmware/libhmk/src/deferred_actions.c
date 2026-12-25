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

#include "deferred_actions.h"

#include "eeconfig.h"
#include "hardware/hardware.h"
#include "layout.h"

// Lock for the deferred action queue
static bool queue_lock;

// Compact deferred action queue (in-place compaction prevents non-contiguous
// ready entries from corrupting queue indices)
uint32_t deferred_action_pending_count;
#define queue_size deferred_action_pending_count
static deferred_action_t queue[MAX_DEFERRED_ACTIONS];

static void deferred_action_execute(const deferred_action_t *action) {
  static deferred_action_t deferred_action = {0};

  switch (action->type) {
  case DEFERRED_ACTION_TYPE_PRESS:
    layout_register(action->key, action->keycode);
    break;

  case DEFERRED_ACTION_TYPE_RELEASE:
    layout_unregister(action->key, action->keycode);
    break;

  case DEFERRED_ACTION_TYPE_TAP:
    deferred_action = (deferred_action_t){
        .type = DEFERRED_ACTION_TYPE_RELEASE,
        .key = action->key,
        .keycode = action->keycode,
    };
    if (deferred_action_push(&deferred_action))
      // We only perform the tap action if the release action was successfully
      // enqueued. Otherwise, the key will be stuck in the pressed state.
      layout_register(action->key, action->keycode);
    break;

  default:
    break;
  }
}

void deferred_action_init(void) {
  queue_lock = false;
  queue_size = 0;
}

HMK_RAMFUNC bool deferred_action_push(const deferred_action_t *action) {
  if (queue_lock || queue_size >= MAX_DEFERRED_ACTIONS)
    return false;

  queue_lock = true;

  deferred_action_t *slot = &queue[queue_size++];
  *slot = *action;
  slot->wait_ms = (action->type == DEFERRED_ACTION_TYPE_PRESS)
                      ? 1U
                      : (uint16_t)M_MAX(1U, (uint32_t)CURRENT_PROFILE.tick_rate);
  slot->enqueued_ms = timer_read_fast();

  queue_lock = false;

  return true;
}

HMK_RAMFUNC bool deferred_action_cancel(uint8_t key, uint8_t keycode,
                                        uint8_t type) {
  if (queue_lock || queue_size == 0)
    return false;

  queue_lock = true;

  bool cancelled = false;
  for (uint32_t i = 0; i < queue_size; i++) {
    if (queue[i].key == key && queue[i].keycode == keycode &&
        queue[i].type == type) {
      for (uint32_t j = i; j + 1U < queue_size; j++) {
        queue[j] = queue[j + 1U];
      }
      queue_size--;
      cancelled = true;
      break;
    }
  }

  queue_lock = false;
  return cancelled;
}

HMK_RAMFUNC void deferred_action_process(void) {
  static deferred_action_t buffer[MAX_DEFERRED_ACTIONS];

  if (queue_lock || queue_size == 0)
    return;

  const uint32_t now = timer_read_fast();

  queue_lock = true;

  // Compact remaining entries in place and copy ready actions to `buffer` so
  // the queue can be unlocked before executing callbacks.
  uint32_t action_count = 0;
  uint32_t remaining_count = 0;
  const uint16_t max_wait_ms =
      (uint16_t)M_MAX(1U, (uint32_t)CURRENT_PROFILE.tick_rate);

  for (uint32_t i = 0; i < queue_size; i++) {
    deferred_action_t action = queue[i];
    const uint32_t wait_ms =
        (action.wait_ms > max_wait_ms) ? (uint32_t)max_wait_ms
                                       : (uint32_t)action.wait_ms;

    // Strict `>` guarantees at least `wait_ms` FULL milliseconds elapsed,
    // guarding against sub-ms SysTick boundary collapse when tick_rate == 1.
    if ((now - action.enqueued_ms) > wait_ms)
      buffer[action_count++] = action;
    else
      queue[remaining_count++] = action;
  }
  queue_size = remaining_count;

  queue_lock = false;

  // Execute all ready actions
  for (uint32_t i = 0; i < action_count; i++)
    deferred_action_execute(&buffer[i]);
}

void deferred_action_clear(void) {
  static deferred_action_t pending[MAX_DEFERRED_ACTIONS];

  if (queue_lock || queue_size == 0)
    return;

  queue_lock = true;

  const uint32_t count = queue_size;
  for (uint32_t i = 0; i < count; i++)
    pending[i] = queue[i];
  queue_size = 0;

  queue_lock = false;

  // Release any already-registered tap keys immediately; discard pending
  // press/tap actions so they cannot fire after profile switch or reload.
  for (uint32_t i = 0; i < count; i++) {
    if (pending[i].type == DEFERRED_ACTION_TYPE_RELEASE)
      layout_unregister(pending[i].key, pending[i].keycode);
  }
}
