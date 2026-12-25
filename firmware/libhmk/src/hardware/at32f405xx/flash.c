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

void flash_init(void) {}

static bool flash_power_is_safe(void) {
  if (pwc_flag_get(PWC_PVM_OUTPUT_FLAG) == SET || analog_is_brownout()) {
    board_record_pvm_brownout();
    return false;
  }
  return true;
}

bool flash_erase(uint32_t sector) {
#if defined(MAD60HE_BRINGUP_USB_ONLY) && MAD60HE_BRINGUP_USB_ONLY
  (void)sector;
  return false;
#else
#if defined(MAD60HE_V2_SAFE_BOOT)
  if (sector < (WL_BASE_ADDRESS / FLASH_SECTOR_SIZE))
    return false;
#endif
  if (sector >= FLASH_NUM_SECTORS)
    return false;
  if (!flash_power_is_safe())
    return false;

  flash_unlock();
  bool success =
      (flash_operation_wait_for(ERASE_TIMEOUT) != FLASH_OPERATE_TIMEOUT);
  if (!success) {
    flash_lock();
    return false;
  }
  flash_flag_clear(FLASH_PRGMERR_FLAG | FLASH_EPPERR_FLAG);
  success = (flash_sector_erase(FLASH_BASE + sector * FLASH_SECTOR_SIZE) ==
             FLASH_OPERATE_DONE);
  flash_lock();

  return success;
#endif
}

bool flash_read(uint32_t addr, void *buf, uint32_t len) {
  if ((addr & 3U) != 0U || len > ((uint32_t)FLASH_SIZE / 4U) ||
      addr > ((uint32_t)FLASH_SIZE - len * 4U))
    return false;

  memcpy(buf, (void *)(FLASH_BASE + addr), len * 4U);

  return true;
}

bool flash_write(uint32_t addr, const void *buf, uint32_t len) {
#if defined(MAD60HE_BRINGUP_USB_ONLY) && MAD60HE_BRINGUP_USB_ONLY
  (void)addr;
  (void)buf;
  (void)len;
  return false;
#else
#if defined(MAD60HE_V2_SAFE_BOOT)
  if (addr < WL_BASE_ADDRESS)
    return false;
#endif
  if ((addr & 3U) != 0U || len > ((uint32_t)FLASH_SIZE / 4U) ||
      addr > ((uint32_t)FLASH_SIZE - len * 4U))
    return false;
  if (!flash_power_is_safe())
    return false;

  const uint8_t *buf8 = (const uint8_t *)buf;

  flash_unlock();
  flash_flag_clear(FLASH_PRGMERR_FLAG | FLASH_EPPERR_FLAG);
  for (uint32_t i = 0; i < len; i++) {
#if defined(MAD60HE_V2_SAFE_BOOT)
    if ((i & 0xFFU) == 0U)
      board_watchdog_feed();
#endif
    if ((i & 0x3FU) == 0U && !flash_power_is_safe()) {
      flash_lock();
      return false;
    }
    uint32_t word;
    memcpy(&word, buf8 + i * 4U, sizeof(word));
    if (flash_word_program(FLASH_BASE + addr + i * 4U, word) !=
        FLASH_OPERATE_DONE) {
      flash_lock();
      return false;
    }
  }
  flash_lock();

  return true;
#endif
}
