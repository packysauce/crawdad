/* The test image's own layout: QEMU's `virt` machine with `-bios none` starts executing at the
 * bottom of RAM, 0x8000_0000, so `_start` has to be there. This is deliberately *not* the
 * kernel's link.ld — that one takes its windows from the machine table (0x0000/0x4000 on the
 * Pocket), and a test image that reused it would be testing where the Pocket puts memory rather
 * than what the code does. */
ENTRY(_start)

MEMORY
{
    RAM (rwx) : ORIGIN = 0x80000000, LENGTH = 16M
}

SECTIONS
{
    .text : {
        *(.text.entry)
        . = ALIGN(4);
        *(.text .text.*)
    } > RAM

    .rodata : { *(.rodata .rodata.*) *(.srodata .srodata.*) } > RAM
    .data   : { *(.data .data.*) *(.sdata .sdata.*) } > RAM

    .bss (NOLOAD) : {
        __bss_start = .;
        *(.bss .bss.*) *(.sbss .sbss.*) *(COMMON)
        __bss_end = .;
    } > RAM

    __stack_top = ORIGIN(RAM) + LENGTH(RAM);
    ASSERT(_start == ORIGIN(RAM), "the entry point is not at the base of RAM")

    /DISCARD/ : { *(.eh_frame) *(.eh_frame_hdr) *(.comment) }
}
