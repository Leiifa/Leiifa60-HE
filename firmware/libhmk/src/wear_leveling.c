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

#include "wear_leveling.h"

#include "crc32.h"
#include "hardware/hardware.h"
#include "matrix.h"
#include "tusb.h"

typedef enum {
  WL_STATUS_FAILED = 0,
  WL_STATUS_OK,
  // Same as WL_STATUS_OK, but the backing store was consolidated while
  // performing the operation
  WL_STATUS_CONSOLIDATED,
  // Consolidation deferred by 5-second flash wear-protection cooldown
  WL_STATUS_COOLDOWN,
} wear_leveling_status_t;

// Reserve 4 bytes of CRC32 checksum for the consolidated data
#define WL_CRC_ADDR WL_VIRTUAL_SIZE
// The write log starts after the CRC32 checksum.
#define WL_LOG_START_ADDR (WL_CRC_ADDR + 4)

#define WL_DEBOUNCE_MS            1500U
#define WL_CONSOLIDATE_COOLDOWN_MS 5000U
#define WL_DIRTY_CHUNK_SHIFT      5U /* 32 bytes per dirty bit */
#define WL_DIRTY_CHUNK_SIZE       (1U << WL_DIRTY_CHUNK_SHIFT)
#define WL_DIRTY_NUM_CHUNKS       (WL_VIRTUAL_SIZE / WL_DIRTY_CHUNK_SIZE)
#define WL_DIRTY_WORDS            ((WL_DIRTY_NUM_CHUNKS + 31U) / 32U)

_Static_assert((WL_VIRTUAL_SIZE % WL_DIRTY_CHUNK_SIZE) == 0U,
               "WL_VIRTUAL_SIZE must be a multiple of 32 bytes");

__attribute__((aligned(4))) uint8_t wl_cache[WL_VIRTUAL_SIZE];
volatile uint8_t wl_dirty_fast = 0U;

static uint32_t wl_dirty_chunks[WL_DIRTY_WORDS];
static uint32_t wl_dirty_since_ms = 0U;
static uint32_t wl_erase_count = 0UL;
static bool wl_ram_fallback = false;
static bool wl_consolidate_has_run = false;
static uint32_t wl_last_consolidate_ms = 0U;

static void wl_clear_dirty_bitmap(void) {
  memset(wl_dirty_chunks, 0, sizeof(wl_dirty_chunks));
  wl_dirty_fast = 0U;
}

#if !(defined(MAD60HE_BRINGUP_USB_ONLY) && MAD60HE_BRINGUP_USB_ONLY)
static uint32_t starting_sector;
static uint32_t base_address;
static uint32_t write_address;

static bool wear_leveling_flash_erase(void) {
  for (uint32_t i = starting_sector; i < FLASH_NUM_SECTORS; i++) {
#if defined(MAD60HE_V2_SAFE_BOOT)
    board_watchdog_feed();
#endif
    if (tud_inited())
      tud_task();
    if (!flash_erase(i))
      return false;
  }

  return true;
}

__attribute__((always_inline)) static inline bool
wear_leveling_flash_read(uint32_t addr, void *buf, uint32_t len) {
  return flash_read(base_address + addr, buf, len);
}

__attribute__((always_inline)) static inline bool
wear_leveling_flash_write(uint32_t addr, const void *buf, uint32_t len) {
  return flash_write(base_address + addr, buf, len);
}
#endif

static void wear_leveling_clear_cache(void) {
  uint32_t *wl_cache32 = (uint32_t *)wl_cache;
  for (uint32_t i = 0; i < WL_VIRTUAL_SIZE / 4; i++)
    wl_cache32[i] = FLASH_EMPTY_VAL;
  wl_clear_dirty_bitmap();
#if !(defined(MAD60HE_BRINGUP_USB_ONLY) && MAD60HE_BRINGUP_USB_ONLY)
  write_address = WL_LOG_START_ADDR;
#endif
}

#if !(defined(MAD60HE_BRINGUP_USB_ONLY) && MAD60HE_BRINGUP_USB_ONLY)
static wear_leveling_status_t wear_leveling_read_consolidated(void) {
  wear_leveling_status_t status = WL_STATUS_OK;

  if (!wear_leveling_flash_read(0, wl_cache, WL_VIRTUAL_SIZE / 4))
    status = WL_STATUS_FAILED;

  if (status != WL_STATUS_FAILED) {
    const uint32_t expected = crc32_compute(wl_cache, WL_VIRTUAL_SIZE, 0);
    uint32_t actual;

    if (!wear_leveling_flash_read(WL_CRC_ADDR, &actual, 1) ||
        actual != expected)
      status = WL_STATUS_FAILED;
  }

  if (status == WL_STATUS_FAILED)
    wear_leveling_clear_cache();

  return status;
}

static wear_leveling_status_t wear_leveling_write_consolidated(void) {
  wear_leveling_status_t status = WL_STATUS_CONSOLIDATED;

  if (!wear_leveling_flash_write(0, wl_cache, WL_VIRTUAL_SIZE / 4))
    status = WL_STATUS_FAILED;

  if (status != WL_STATUS_FAILED) {
    const uint32_t checksum = crc32_compute(wl_cache, WL_VIRTUAL_SIZE, 0);

    if (!wear_leveling_flash_write(WL_CRC_ADDR, &checksum, 1))
      status = WL_STATUS_FAILED;
  }

  return status;
}

static wear_leveling_status_t wear_leveling_consolidate_force(bool force) {
  if (!force && wl_consolidate_has_run &&
      timer_elapsed(wl_last_consolidate_ms) < WL_CONSOLIDATE_COOLDOWN_MS) {
    return WL_STATUS_COOLDOWN;
  }

  if (!wear_leveling_flash_erase())
    return WL_STATUS_FAILED;

  const wear_leveling_status_t status = wear_leveling_write_consolidated();
  write_address = WL_LOG_START_ADDR;
  if (status == WL_STATUS_CONSOLIDATED) {
    wl_erase_count++;
    wl_consolidate_has_run = true;
    wl_last_consolidate_ms = timer_read_fast();
    wl_clear_dirty_bitmap();
  }

  return status;
}

static wear_leveling_status_t wear_leveling_consolidate_if_needed(bool force) {
  if (write_address >= WL_BACKING_STORE_SIZE)
    return wear_leveling_consolidate_force(force);

  return WL_STATUS_OK;
}

static wear_leveling_status_t wear_leveling_replay_log(void) {
  wear_leveling_status_t status = WL_STATUS_OK;
  uint32_t addr = WL_LOG_START_ADDR;

  while (addr < WL_BACKING_STORE_SIZE) {
    uint32_t value;

    if (!wear_leveling_flash_read(addr, &value, 1)) {
      status = WL_STATUS_FAILED;
      break;
    }
    if (value == FLASH_EMPTY_VAL) {
      if (addr + 4U < WL_BACKING_STORE_SIZE) {
        uint32_t next_val = FLASH_EMPTY_VAL;
        if (!wear_leveling_flash_read(addr + 4U, &next_val, 1) ||
            next_val != FLASH_EMPTY_VAL) {
          status = WL_STATUS_FAILED;
        }
      }
      break;
    }
    addr += 4;

    wl_log_entry_t entry;
    entry.raw[0] = value;

    if (entry.fields.len == 0 || entry.fields.len > WL_MAX_BYTES_PER_ENTRY ||
        (uint32_t)entry.fields.addr + (uint32_t)entry.fields.len >
            WL_VIRTUAL_SIZE) {
      status = WL_STATUS_FAILED;
      break;
    }

    if (entry.fields.len > 2) {
      if (addr + 4U > WL_BACKING_STORE_SIZE ||
          !wear_leveling_flash_read(addr, &entry.raw[1], 1)) {
        status = WL_STATUS_FAILED;
        break;
      }
      addr += 4;
    }

    memcpy(wl_cache + entry.fields.addr, entry.fields.data, entry.fields.len);
  }

  write_address = addr;
  if (status == WL_STATUS_FAILED)
    status = wear_leveling_consolidate_force(true);
  else
    status = wear_leveling_consolidate_if_needed(true);

  return status;
}

static wear_leveling_status_t wear_leveling_append(uint32_t value, bool force) {
  if (!wear_leveling_flash_write(write_address, &value, 1))
    return WL_STATUS_FAILED;
  write_address += 4;

  return wear_leveling_consolidate_if_needed(force);
}

static wear_leveling_status_t
wear_leveling_write_raw(uint32_t addr, const void *buf, uint32_t len,
                        bool force) {
  const uint8_t *buf8 = buf;

  while (len > 0) {
    const uint32_t write_len = M_MIN(len, WL_MAX_BYTES_PER_ENTRY);
    wl_log_entry_t entry = {0};

    entry.fields.addr = (uint16_t)addr;
    entry.fields.len = (uint16_t)write_len;
    memcpy(entry.fields.data, buf8, write_len);

    if (write_len > 2) {
      if (write_address + 8U > WL_BACKING_STORE_SIZE)
        return wear_leveling_consolidate_force(force);

      if (!wear_leveling_flash_write(write_address + 4U, &entry.raw[1], 1))
        return WL_STATUS_FAILED;
      if (!wear_leveling_flash_write(write_address, &entry.raw[0], 1))
        return WL_STATUS_FAILED;
      write_address += 8U;

      const wear_leveling_status_t status =
          wear_leveling_consolidate_if_needed(force);
      if (status != WL_STATUS_OK)
        return status;
    } else {
      if (write_address + 4U > WL_BACKING_STORE_SIZE)
        return wear_leveling_consolidate_force(force);

      const wear_leveling_status_t status =
          wear_leveling_append(entry.raw[0], force);
      if (status != WL_STATUS_OK)
        return status;
    }

    addr += write_len;
    buf8 += write_len;
    len -= write_len;
  }

  return WL_STATUS_OK;
}

static void wear_leveling_flush_internal(bool force) {
  if (!wl_dirty_fast)
    return;
  if (!force && timer_elapsed(wl_dirty_since_ms) < WL_DEBOUNCE_MS)
    return;
  if (wl_ram_fallback) {
    return;
  }

  uint32_t chunk = 0U;
  while (chunk < WL_DIRTY_NUM_CHUNKS) {
    const uint32_t word = chunk >> 5U;
    if (wl_dirty_chunks[word] == 0U) {
      chunk = (word + 1U) << 5U;
      continue;
    }
    const uint32_t bit = 1UL << (chunk & 31U);
    if ((wl_dirty_chunks[word] & bit) == 0U) {
      chunk++;
      continue;
    }

    const uint32_t run_start = chunk;
    while (chunk < WL_DIRTY_NUM_CHUNKS &&
           (wl_dirty_chunks[chunk >> 5U] & (1UL << (chunk & 31U))) != 0U) {
      chunk++;
    }
    const uint32_t byte_addr = run_start << WL_DIRTY_CHUNK_SHIFT;
    const uint32_t byte_len = (chunk - run_start) << WL_DIRTY_CHUNK_SHIFT;

    const wear_leveling_status_t st =
        wear_leveling_write_raw(byte_addr, wl_cache + byte_addr, byte_len,
                                force);
    if (st == WL_STATUS_CONSOLIDATED) {
      /* Consolidation already committed full wl_cache & cleared bitmap */
      return;
    }
    if (st == WL_STATUS_FAILED || st == WL_STATUS_COOLDOWN) {
      /* Retry cleanly after debounce/cooldown or once brown-out clears */
      wl_dirty_since_ms = timer_read_fast();
      return;
    }

    for (uint32_t c = run_start; c < chunk; c++) {
      wl_dirty_chunks[c >> 5U] &= ~(1UL << (c & 31U));
    }
  }

  wl_dirty_fast = 0U;
}
#endif

void wear_leveling_init(void) {
  wl_erase_count = 0UL;
  wl_ram_fallback = false;
  wl_consolidate_has_run = false;
  wl_last_consolidate_ms = 0U;
  wl_clear_dirty_bitmap();
#if defined(MAD60HE_BRINGUP_USB_ONLY) && MAD60HE_BRINGUP_USB_ONLY
  wear_leveling_clear_cache();
#else
  uint32_t reserved_size = 0;
  for (uint32_t i = FLASH_NUM_SECTORS; i-- > 0;) {
    reserved_size += flash_sector_size(i);
    if (reserved_size >= WL_BACKING_STORE_SIZE) {
      starting_sector = i;
      break;
    }
  }
  base_address = FLASH_SIZE - reserved_size;
  wear_leveling_clear_cache();

  wear_leveling_status_t status = wear_leveling_read_consolidated();
  if (status != WL_STATUS_FAILED)
    status = wear_leveling_replay_log();
  else
    status = wear_leveling_erase() ? WL_STATUS_CONSOLIDATED : WL_STATUS_FAILED;

  if (status == WL_STATUS_FAILED) {
    /* P0-T2/T3: Never drop into 373B:210D bootloader on transient low-voltage
     * flash failure at cold boot — degrade gracefully to RAM-only defaults! */
    wl_ram_fallback = true;
    wear_leveling_clear_cache();
  }
#endif
}

bool wear_leveling_erase(void) {
  wear_leveling_clear_cache();
#if defined(MAD60HE_BRINGUP_USB_ONLY) && MAD60HE_BRINGUP_USB_ONLY
  return true;
#else
  if (wl_ram_fallback)
    return false;
  return wear_leveling_consolidate_force(true) != WL_STATUS_FAILED;
#endif
}

bool wear_leveling_read(uint32_t addr, void *buf, uint32_t len) {
  if (addr > WL_VIRTUAL_SIZE || len > WL_VIRTUAL_SIZE - addr)
    return false;

  memcpy(buf, wl_cache + addr, len);

  return true;
}

bool wear_leveling_write(uint32_t addr, const void *buf, uint32_t len) {
  if (addr > WL_VIRTUAL_SIZE || len > WL_VIRTUAL_SIZE - addr)
    return false;

  const uint8_t *buf8 = buf;

  while (len > 0 && *buf8 == wl_cache[addr]) {
    buf8++;
    addr++;
    len--;
  }
  while (len > 0 && buf8[len - 1] == wl_cache[addr + len - 1])
    len--;

  if (len == 0)
    return true;

  memcpy(wl_cache + addr, buf8, len);

#if defined(MAD60HE_BRINGUP_USB_ONLY) && MAD60HE_BRINGUP_USB_ONLY
  return true;
#else
  if (wl_ram_fallback)
    return true;

  wear_leveling_status_t status =
      wear_leveling_write_raw(addr, buf8, len, true);
  if (status == WL_STATUS_OK)
    status = wear_leveling_consolidate_if_needed(true);

  return status != WL_STATUS_FAILED;
#endif
}

bool wear_leveling_write_deferred(uint32_t addr, const void *buf,
                                  uint32_t len) {
  if (addr > WL_VIRTUAL_SIZE || len > WL_VIRTUAL_SIZE - addr)
    return false;

  const uint8_t *buf8 = buf;
  while (len > 0 && *buf8 == wl_cache[addr]) {
    buf8++;
    addr++;
    len--;
  }
  while (len > 0 && buf8[len - 1] == wl_cache[addr + len - 1])
    len--;

  if (len == 0)
    return true;

  memcpy(wl_cache + addr, buf8, len);

#if !(defined(MAD60HE_BRINGUP_USB_ONLY) && MAD60HE_BRINGUP_USB_ONLY)
  if (!wl_ram_fallback) {
    const uint32_t first_chunk = addr >> WL_DIRTY_CHUNK_SHIFT;
    const uint32_t last_chunk = (addr + len - 1U) >> WL_DIRTY_CHUNK_SHIFT;
    for (uint32_t c = first_chunk; c <= last_chunk; c++) {
      wl_dirty_chunks[c >> 5U] |= (1UL << (c & 31U));
    }
    wl_dirty_since_ms = timer_read_fast();
    wl_dirty_fast = 1U;
  }
#endif
  return true;
}

void wear_leveling_flush_if_due(void) {
#if !(defined(MAD60HE_BRINGUP_USB_ONLY) && MAD60HE_BRINGUP_USB_ONLY)
  if (matrix_has_active_travel_fast())
    return;
  wear_leveling_flush_internal(false);
#endif
}

void wear_leveling_flush_pending(void) {
#if !(defined(MAD60HE_BRINGUP_USB_ONLY) && MAD60HE_BRINGUP_USB_ONLY)
  wear_leveling_flush_internal(true);
#endif
}

uint32_t wear_leveling_get_erase_count(void) { return wl_erase_count; }

bool wear_leveling_is_ram_fallback(void) { return wl_ram_fallback; }
