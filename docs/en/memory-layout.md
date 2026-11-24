# Memory layout overview

[한국어](../ko/memory-layout.md)

Last updated: before the first commit

This document describes the virtual address space that the kernel rebuilds
after the initial boot environment provided by the bootloader.

At the time of writing, x86_64 is the kernel's only target architecture, so
this document assumes an x86_64 CPU.

## Overview

### Capacity limit

The kernel assumes that the computer has at most 64TiB of physical memory.
If more than 64TiB of memory is installed, the kernel panics.

### Address space regions

With x86_64 4-level paging, the available virtual address space is 256TiB.

The kernel divides this space into three main regions:

1. User memory region
    - [0 ~ 128TiB), corresponding to Q1 and Q2.
    - Used by user processes. The corresponding page tables may change on
      each context switch.
2. Direct Map region
    - [128 ~ 192TiB), corresponding to Q3.
    - A physical address is mapped at virtual address
      `0xffff800000000000 + physical address`. Subtracting
      `0xffff800000000000` from a Direct Map virtual address gives the physical
      address.
3. General kernel region
    - [192 ~ 256TiB), corresponding to Q4.
    - Reservations for specific uses, such as the kernel heap, MMIO, kernel
      stacks, and kernel image, are described below.

## General kernel region

The following general kernel regions are currently reserved:

| Address                                 | Purpose                   | Size    |
| --------------------------------------- | ------------------------- | ------- |
| 0xffffc00000000000 ~ 0xffffdfffffffffff | General kernel allocation | 32TiB   |
| 0xffffe00000000000 ~ 0xffffefffffffffff | Unallocated               | 16TiB   |
| 0xfffff00000000000 ~ 0xfffff0ffffffffff | MMIO                      | 1TiB    |
| 0xfffff10000000000 ~ 0xfffffdffffffffff | Unallocated               | 13TiB   |
| 0xfffffe0000000000 ~ 0xfffffeffffffffff | Kernel stacks             | 1TiB    |
| 0xffffff0000000000 ~ 0xffffffff7fffffff | Unallocated               | 1022GiB |
| 0xffffffff80000000 ~ 0xffffffffffffffff | Kernel image              | 2GiB    |

### General kernel allocation space

Details to be added here.

### MMIO space

Details to be added here.

### Kernel stacks

A total of 1TiB is reserved for kernel stacks, from address
0xfffffe0000000000 to 0xfffffeffffffffff.

Each stack occupies a fixed 64KiB slot, allowing the system to have up to
2^24 kernel stacks.

The kernel stack region is divided into four equal parts. The first three
parts hold stacks for ordinary kernel tasks, while the fourth is reserved
separately for work such as IRQ handling.

### Kernel image

Details to be added here.
