/* The machine's BRAM starts at 0, and the first program is loaded at its bottom. */
ENTRY(_start)

SECTIONS
{
    . = 0x00000000;
    .text : { *(.text.entry) *(.text .text.*) }
    .rodata : { *(.rodata .rodata.*) }
    .data : { *(.data .data.*) }
    .bss : { *(.bss .bss.*) *(COMMON) }
    /DISCARD/ : { *(.eh_frame) *(.comment) }
}
