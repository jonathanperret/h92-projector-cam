/* One flat image for address 0, where the first stage puts it, and the loaders too. It starts at its first word. */
MEMORY { RAM : ORIGIN = 0, LENGTH = 8M }
ENTRY(_vectors)
SECTIONS
{
  .text 0 : { KEEP(*(.vectors)) *(.text .text.*) } > RAM
  .rodata : ALIGN(16) { *(.rodata .rodata.*) } > RAM
  .h92.link : { KEEP(*(.h92.link)) } > RAM
  .data : ALIGN(16) { *(.data .data.*) . = ALIGN(16); } > RAM
  __image_end = .;
  .bss (NOLOAD) : ALIGN(16) { __bss_start = .; *(.bss .bss.* COMMON) . = ALIGN(16); __bss_end = .; } > RAM
  .stack (NOLOAD) : ALIGN(16) { . += 0x10000; __stack = .; } > RAM
  __end = .;
  /DISCARD/ : { *(.ARM.exidx .ARM.exidx.* .ARM.extab .ARM.extab.*) *(.comment) *(.note .note.*) }
}
/* Its place in the flash (`../versions/src/lib.rs`), behind the record */
ASSERT(__image_end <= 0x1FF00, "the rescue program is too large for its place in the flash")
/* What the computer sends goes there (`IMAGE` in src/main.rs) */
ASSERT(__end <= 0x200000, "the rescue program runs into the room for images")
