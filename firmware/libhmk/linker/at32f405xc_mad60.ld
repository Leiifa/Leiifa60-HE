/*
 * Linker script for MADLIONS MAD60 HE V2 Ultra (Artery AT32F405RCT7)
 * running downstream of the untouched 32 KB factory DuckBread IAP bootloader.
 *
 * Flash layout (256 KB total, 128 x 2 KB pages):
 *   0x08000000 .. 0x08007FFF  (32 KB)  Factory DuckBread IAP bootloader (UNTOUCHED)
 *   0x08008000 .. 0x0800FFFF  (32 KB)  Factory EasyFlash partition (UNTOUCHED)
 *   0x08010000 .. WL_BASE-1   (120 KB) Custom libhmk application (this image)
 *   0x0802E000 .. 0x0803FFFF  (72 KB)  libhmk wear-leveling EEPROM backing store
 *
 * SRAM layout (96 KB guaranteed default, NOT 102 KB!):
 *   0x20000000 .. 0x20017FEF  (96 KB - 16 B)  App RAM + stack (_estack = 0x20017FF0)
 *   0x20017FF0 .. 0x20017FF3  (4 B)           _mad60_crash_cookie (WDT self-recovery)
 *   0x20017FF4 .. 0x20017FF7  (4 B)           _mad60_boot_flags
 *   0x20017FF8 .. 0x20017FFB  (4 B)           _mad60_dfu_flag
 *   0x20017FFC .. 0x20017FFF  (4 B)           _board_bootloader_flag (DuckBread 0x96969696)
 */

ENTRY(Reset_Handler)
EXTERN(g_pfnVectors)

BASE_ADDR = 0x08000000;
APP_OFFSET = 0x00010000;

/* Strictly reserve top 16 bytes of 96 KB SRAM (8-byte aligned _estack) */
_estack                = 0x20017FF0;
_mad60_crash_cookie    = 0x20017FF0;
_mad60_boot_flags      = 0x20017FF4;
_mad60_dfu_flag        = 0x20017FF8;
_board_bootloader_flag = 0x20017FFC;

_Min_Heap_Size  = 0x200;
_Min_Stack_Size = 0x800;

MEMORY
{
  FLASH (rx)    : ORIGIN = BASE_ADDR + APP_OFFSET, LENGTH = WL_BASE_ADDRESS - APP_OFFSET
  FLASH_WL (r)  : ORIGIN = BASE_ADDR + WL_BASE_ADDRESS, LENGTH = FLASH_SIZE - WL_BASE_ADDRESS
  RAM (xrw)     : ORIGIN = 0x20000000, LENGTH = 96K - 16
}

SECTIONS
{
  /* Page 0 (0x08010000..0x080107FF): vector table + boot integrity header +
   * startup/fault/CRC32 recovery code ALL pinned inside Page 0 so any
   * mid-flash power outage after Page 0 is caught cleanly on next power-up! */
  .isr_vector :
  {
    . = ALIGN(4);
    _app_start = .;
    KEEP(*(.isr_vector))
    . = ALIGN(16);
    KEEP(*(.mad60_boot_hdr))
    . = ALIGN(4);
    *(.text.Reset_Handler)
    *(.text.mad60_boot_safe*)
    *(.text.SystemInit)
    . = ALIGN(4);
    _page0_boot_end = .;
  } >FLASH

  /* Hard compile-time guarantee that all recovery code fits inside Page 0 (2048 B) */
  ASSERT((_page0_boot_end - _app_start) <= 2048,
         "ERROR: Page-0 boot/fault/CRC32 recovery code exceeded 2 KB Page 0!")

  .text :
  {
    . = ALIGN(4);
    *(.text)
    *(.text*)
    *(.glue_7)
    *(.glue_7t)
    *(.eh_frame)

    KEEP (*(.init))
    KEEP (*(.fini))

    . = ALIGN(4);
    _etext = .;
  } >FLASH

  .rodata :
  {
    . = ALIGN(4);
    *(.rodata)
    *(.rodata*)
    . = ALIGN(4);
  } >FLASH

  .ARM.extab : { *(.ARM.extab* .gnu.linkonce.armextab.*) } >FLASH
  .ARM : {
    __exidx_start = .;
    *(.ARM.exidx*)
    __exidx_end = .;
  } >FLASH

  .preinit_array :
  {
    PROVIDE_HIDDEN (__preinit_array_start = .);
    KEEP (*(.preinit_array*))
    PROVIDE_HIDDEN (__preinit_array_end = .);
  } >FLASH

  .init_array :
  {
    PROVIDE_HIDDEN (__init_array_start = .);
    KEEP (*(SORT(.init_array.*)))
    KEEP (*(.init_array*))
    PROVIDE_HIDDEN (__init_array_end = .);
  } >FLASH

  .fini_array :
  {
    PROVIDE_HIDDEN (__fini_array_start = .);
    KEEP (*(SORT(.fini_array.*)))
    KEEP (*(.fini_array*))
    PROVIDE_HIDDEN (__fini_array_end = .);
  } >FLASH

  _siramfunc = LOADADDR(.ramfunc);

  .ramfunc :
  {
    . = ALIGN(4);
    _sramfunc = .;
    *(.ramfunc)
    *(.ramfunc*)
    . = ALIGN(4);
    _eramfunc = .;
  } >RAM AT> FLASH

  _sidata = LOADADDR(.data);

  .data :
  {
    . = ALIGN(4);
    _sdata = .;
    *(.data)
    *(.data*)
    . = ALIGN(4);
    _edata = .;
  } >RAM AT> FLASH

  . = ALIGN(4);
  .bss :
  {
    _sbss = .;
    __bss_start__ = _sbss;
    *(.bss)
    *(.bss*)
    *(COMMON)
    . = ALIGN(4);
    _ebss = .;
    __bss_end__ = _ebss;
  } >RAM

  ._user_heap_stack :
  {
    . = ALIGN(8);
    PROVIDE ( end = . );
    PROVIDE ( _end = . );
    . = . + _Min_Heap_Size;
    . = . + _Min_Stack_Size;
    . = ALIGN(8);
  } >RAM

  /DISCARD/ :
  {
    libc.a ( * )
    libm.a ( * )
    libgcc.a ( * )
  }

  .ARM.attributes 0 : { *(.ARM.attributes) }
}
