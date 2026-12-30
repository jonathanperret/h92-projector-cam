MEMORY { ROM : ORIGIN = 0x08000000, LENGTH = 64K  IWRAM : ORIGIN = 0x03000400, LENGTH = 1K }
ENTRY(_start)
SECTIONS
{
  .text : { *(.start) *(.text .text.*) *(.rodata .rodata.*) } > ROM
  .bss (NOLOAD) : { *(.bss .bss.* COMMON) } > IWRAM
  /DISCARD/ : { *(.data .data.*) *(.ARM.*) *(.comment) *(.note*) }
}
