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

#pragma once

#include "common.h"

//--------------------------------------------------------------------+
// Deferred Actions
//--------------------------------------------------------------------+

#if !defined(MAX_DEFERRED_ACTIONS)
// Maximum number of deferred actions for each matrix scan
#define MAX_DEFERRED_ACTIONS 16
#endif

_Static_assert(M_IS_POWER_OF_TWO(MAX_DEFERRED_ACTIONS),
               "MAX_DEFERRED_ACTIONS must be a power of two");

// Deferred action type
typedef enum {
  DEFERRED_ACTION_TYPE_NONE = 0,
  DEFERRED_ACTION_TYPE_PRESS,
  DEFERRED_ACTION_TYPE_RELEASE,
  DEFERRED_ACTION_TYPE_TAP,
  DEFERRED_ACTION_TYPE_COUNT,
} deferred_action_type_t;

// Deferred action. The action will be deferred to the next matrix scan. This is
// necessary to implement features like tapping keys and DKS.
typedef struct {
  // Action to perform
  uint8_t type;
  // Key index
  uint8_t key;
  // Keycode associated with the action
  uint8_t keycode;
  // Minimum full milliseconds to wait before executing
  uint16_t wait_ms;
  // Timer snapshot when action was enqueued
  uint32_t enqueued_ms;
} deferred_action_t;

//--------------------------------------------------------------------+
// Deferred Action API
//--------------------------------------------------------------------+

/**
 * @brief Initialize the deferred action module
 *
 * @return None
 */
void deferred_action_init(void);

/**
 * @brief Push a deferred action to the stack
 *
 * The action may not be pushed if the stack is locked or full. The stack is
 * locked if it is being processed.
 *
 * @param action Deferred action
 *
 * @return true if the action was pushed, false otherwise
 */
bool deferred_action_push(const deferred_action_t *action);

/**
 * @brief Process deferred actions whose tick countdown has elapsed
 *
 * @return None
 */
void deferred_action_process(void);

extern uint32_t deferred_action_pending_count;

__attribute__((always_inline)) static inline bool
deferred_action_has_pending(void) {
  return deferred_action_pending_count != 0U;
}

/**
 * @brief Cancel one pending deferred action matching (key, keycode, type)
 *
 * Used by DKS when releasing or replacing a binding whose deferred PRESS has
 * not yet executed, preventing a no-op unregister followed by a stuck key.
 *
 * @param key Key index
 * @param keycode Keycode associated with the action
 * @param type Deferred action type
 *
 * @return true if a matching pending action was found and cancelled
 */
bool deferred_action_cancel(uint8_t key, uint8_t keycode, uint8_t type);

/**
 * @brief Flush pending release actions and discard pending press/tap actions
 *
 * Called when clearing active advanced keys (e.g. profile switch or reload) so
 * already-pressed tap keys are cleanly released while pending presses do not
 * fire after the switch.
 *
 * @return None
 */
void deferred_action_clear(void);
