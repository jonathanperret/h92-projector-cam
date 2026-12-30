/* The first stage runs above the programs that it puts at address 0, which must end below it (`PLACE` in src/main.rs). One sector
   of the flash holds it. */
MEMORY { RAM : ORIGIN = 0x300000, LENGTH = 4K }
ENTRY(_start)
SECTIONS
{
  .text : { KEEP(*(.start)) *(.text .text.*) } > RAM
  .rodata : ALIGN(4) { *(.rodata .rodata.*) } > RAM
  .h92.sound : { KEEP(*(.h92.sound)) } > RAM
  .config : ALIGN(4) { KEEP(*(.config)) . = ALIGN(4); } > RAM
  .bss (NOLOAD) : { *(.data .data.*) *(.bss .bss.* COMMON) } > RAM
  __stack = 0x310000;
  /DISCARD/ : { *(.ARM.exidx .ARM.exidx.* .ARM.extab .ARM.extab.*) *(.comment) *(.note .note.*) }
}
ASSERT(SIZEOF(.bss) == 0, "nothing prepares variables for the first stage")
