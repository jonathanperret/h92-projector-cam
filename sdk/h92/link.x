/* An app is one flat image, linked at address 0, where the SDRAM is once the BootROM or the loader has done its work.
   The exception vectors come first; the image starts at its first word. */
MEMORY { RAM : ORIGIN = 0, LENGTH = 8M }
ENTRY(_vectors)
SECTIONS
{
  .text 0 : { KEEP(*(.vectors)) *(.text .text.*) } > RAM
  .rodata : ALIGN(16) { *(.rodata .rodata.*) } > RAM
  /* `mute` or `sound`: how the app was built. In the image, so that no tool strips it */
  .h92.sound : { KEEP(*(.h92.sound)) } > RAM
  /* Title and icon, for the launcher: `about!` */
  .h92.about : { KEEP(*(.h92.about)) } > RAM
  /* What comes before never changes while the program runs */
  __constant_end = .;
  .data : ALIGN(16) { *(.data .data.*) . = ALIGN(16); } > RAM
  __image_end = .;
  .bss (NOLOAD) : ALIGN(16) { __bss_start = .; *(.bss .bss.* COMMON) . = ALIGN(16); __bss_end = .; } > RAM
  .stack (NOLOAD) : ALIGN(16)
  {
    . += 0x2000; __stack_irq = .;
    . += 0x400; __stack_fault = .;
    . += 0x40000; __stack = .;
  } > RAM
  __heap_start = .;
  __heap_end = ORIGIN(RAM) + LENGTH(RAM);
  /DISCARD/ : { *(.ARM.exidx .ARM.exidx.* .ARM.extab .ARM.extab.*) *(.comment) *(.note .note.*) }
}
/* The loader puts the image in the free memory of the stock firmware before it moves it to 0. The emulator has the same limit. */
ASSERT(__image_end <= 0x500000, "the app is too large for the loader");
