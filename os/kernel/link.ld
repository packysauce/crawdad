/* The machine's BRAM starts at 0, and the first program is loaded at its bottom. */
ENTRY(_start)

SECTIONS
{
    . = 0x00000000;
    .text : { *(.text.entry) . = ALIGN(4); *(.text.trap) *(.text .text.*) }
    .rodata : { *(.rodata .rodata.*) }
    .data : { *(.data .data.*) }
    /* The kernel zeroes this range itself: an image ends at its last non-zero byte, so nothing
       is loaded here and `_start` is what makes a `static` start at its initial value. */
    __bss_start = .;
    .bss : { *(.bss .bss.*) *(COMMON) }
    __bss_end = .;
    /DISCARD/ : { *(.eh_frame) *(.comment) }
}
