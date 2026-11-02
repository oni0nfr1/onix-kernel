OUTPUT_FORMAT(elf64-x86-64)

ENTRY(_start)

PHDRS
{
    /* Limine 부트로더 요청 내용 세그먼트 */
    limine_requests PT_LOAD FLAGS(6);

    text            PT_LOAD FLAGS(5);
    rodata          PT_LOAD FLAGS(4);
    data            PT_LOAD FLAGS(6);
}

SECTIONS
{
    . = 0xffffffff80000000;

    .limine_requests : {
        KEEP(*(.limine_requests_start))
        KEEP(*(.limine_requests))
        KEEP(*(.limine_requests_end))
    } :limine_requests

    . = ALIGN(CONSTANT(MAXPAGESIZE));

    .text : {
        *(.text .text.*)
    } :text

    . = ALIGN(CONSTANT(MAXPAGESIZE));

    .rodata : {
        *(.rodata .rodata.*)
    } :rodata

    . = ALIGN(CONSTANT(MAXPAGESIZE));

    .data : {
        *(.data .data.*)
    } :data

    .got : {
        *(.got .got.*)
    }

    /* .bss는 :data 세그먼트의 맨 마지막에 오게 만들어야 한다. */
    .bss : {
        *(.bss .bss.*)
    } :data



    /DISCARD/ : {
        *(.eh_frame*)
        *(.note .note.*)
    }
}