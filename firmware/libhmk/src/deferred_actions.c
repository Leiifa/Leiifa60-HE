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
static uint32_t queue_size;
static deferred_action_t queue[MAX_DEFERRED_ACTIONS];
static uint32_t last_tick_ms;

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
  last_tick_ms = timer_read();
}

bool deferred_action_push(const deferred_action_t *action) {
  if (queue_lock || queue_size >= MAX_DEFERRED_ACTIONS)
    return false;

  queue_lock = true;

  if (queue_size == 0)
    last_tick_ms = timer_read();

  deferred_action_t *slot = &queue[queue_size++];
  *slot = *action;
  slot->ticks = (uint8_t)M_MAX(1U, (uint32_t)CURRENT_PROFILE.tick_rate);

  queue_lock = false;

  return true;
}

bool deferred_action_cancel(uint8_t key, uint8_t keycode, uint8_t type) {
  if (queue_lock || queue_size == 0)
    return false;

  queue_lock = true;

  bool cancelled = false;
  for (uint32_t i = 0; i < queue_size; i++) {
    if (queue[i].key == key && queue[i].keycode == keycode &&
        queue[i].type == type) {
      if (i + 1 < queue_size) {
        memmove(&queue[i], &queue[i + 1],
                sizeof(deferred_action_t) * (queue_size - i - 1));
      }
      queue_size--;
      cancelled = true;
      break;
    }
  }

  queue_lock = false;
  return cancelled;
}

void deferred_action_process(void) {
  static deferred_action_t buffer[MAX_DEFERRED_ACTIONS];

  if (queue_lock)
    return;

  const uint32_t now = timer_read();
  if (queue_size == 0) {
    last_tick_ms = now;
    return;
  }

  // Pace deferred action countdown strictly at 1 ms per tick (matching
  // `advanced_key_tick()` / `MACRO_ACTION_TAP`), regardless of scan rate.
  const uint32_t elapsed = now - last_tick_ms;
  if (elapsed > 0)
    last_tick_ms = now;

  queue_lock = true;

  // Compact remaining entries in place and copy ready actions to `buffer` so
  // the queue can be unlocked before executing callbacks.
  uint32_t action_count = 0;
  uint32_t remaining_count = 0;
  const uint8_t max_ticks =
      (uint8_t)M_MAX(1U, (uint32_t)CURRENT_PROFILE.tick_rate);

  for (uint32_t i = 0; i < queue_size; i++) {
    deferred_action_t action = queue[i];

    // Make sure the ticks are not greater than the current tick rate
    if (action.ticks > max_ticks)
      action.ticks = max_ticks;

    if (elapsed > 0 && action.ticks > 0) {
      action.ticks =
          (elapsed >= action.ticks) ? 0 : (uint8_t)(action.ticks - elapsed);
    }

    if (action.ticks == 0)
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
  last_tick_ms = timer_read();

  queue_lock = false;

  // Release any already-registered tap keys immediately; discard pending
  // press/tap actions so they cannot fire after profile switch or reload.
  for (uint32_t i = 0; i < count; i++) {
    if (pending[i].type == DEFERRED_ACTION_TYPE_RELEASE)
      layout_unregister(pending[i].key, pending[i].keycode);
  }
}
