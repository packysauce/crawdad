/* The kernel on a machine that boots from the bottom of RAM.
 *
 * `sifive_u` — and QEMU's `-bios none` on any of these — starts executing at 0x8000_0000, which is
 * where HiFive's DDR begins. The Pocket's `link.ld` is different in kind, not just in numbers: its
 * windows are *symbols the generator passes*, because the FPGA's memory is 8 KiB at 0x0000 and
 * 8 KiB at 0x4000 and the table owns those bounds. Here the machine's memory is one window and the
 * linker knows where it starts.
 *
 * So this script has no `--defsym`: the addresses are the platform's, and the table still says so —
 * `soc::machine::Hifive`'s `memory` region is 0x8000_0000 with 2 GiB. The two agree because the
 * number appears in exactly two places, and `make qemu-kernel` fails loudly if the image lands
 * somewhere the machine did not say.
 */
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
        *(.text.trap)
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
