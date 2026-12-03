/* The build passes these window bounds from the machine table. */
ENTRY(_start)

MEMORY
{
    CODE (rx) : ORIGIN = __code_base, LENGTH = __code_size
    DATA (rw) : ORIGIN = __data_base, LENGTH = __data_size
}

SECTIONS
{
    .text : { *(.text.entry) . = ALIGN(4); *(.text.trap) *(.text .text.*) } > CODE
    .rodata : { *(.rodata .rodata.*) *(.srodata .srodata.*) } > CODE
    .data : { *(.data .data.*) *(.sdata .sdata.*) } > DATA
    .bss (NOLOAD) : {
        __bss_start = .;
        *(.bss .bss.*) *(.sbss .sbss.*) *(COMMON)
        __bss_end = .;
    } > DATA
    __stack_top = ORIGIN(DATA) + LENGTH(DATA);
    ASSERT(__bss_end <= __stack_top - __stack_reserve, "kernel data overlaps stack reserve")
    ASSERT(_start == ORIGIN(CODE), "reset entry is not at the code base")
    /DISCARD/ : { *(.eh_frame) *(.comment) }
}
