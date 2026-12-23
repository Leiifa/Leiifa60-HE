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
// Layout API
//--------------------------------------------------------------------+

/**
 * @brief Initialize the layout module
 *
 * @return None
 */
void layout_init(void);

/**
 * @brief Load advanced keys
 *
 * This function loads the advanced keys from the current profile. It should be
 * called whenever the profile changes or the advanced keys are updated.
 *
 * @return None
 */
void layout_load_advanced_keys(void);

/**
 * @brief Reset runtime layer mask, default layer, key lock bitmap, and
 *        release any active normal keys (used by COMMAND_FACTORY_RESET).
 */
void layout_reset_state(void);

bool layout_set_profile(uint8_t profile);

/**
 * @brief Get the currently active layer index
 *
 * @return Active layer index (`< NUM_LAYERS`)
 */
uint8_t layout_get_active_layer(void);

/**
 * @brief Check whether a key has an advanced key binding on the given layer
 *
 * @param layer Layer index
 * @param key Key index
 *
 * @return true if an advanced key is bound to `(layer, key)`
 */
bool layout_key_has_advanced(uint8_t layer, uint8_t key);

/**
 * @brief Layout task
 *
 * @return None
 */
void layout_task(void);

/**
 * @brief Manually register a key press
 *
 * @param key Key code
 * @param keycode Key code
 *
 * @return None
 */
void layout_register(uint8_t key, uint8_t keycode);

/**
 * @brief Manually register a key release
 *
 * @param key Key code
 * @param keycode Key code
 *
 * @return None
 */
void layout_unregister(uint8_t key, uint8_t keycode);
