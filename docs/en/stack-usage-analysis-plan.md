# Kernel stack usage analysis tool plan

[한국어](../ko/stack-usage-analysis-plan.md)

Last updated: before the first commit

Status: planning stage. Tool implementation is deferred to a later stage.

## Purpose

Collect per-function stack usage and call relationships from compilation
output to calculate a safe upper bound on stack usage for each entry point.
Rather than always computing an exact maximum, explicitly report paths for
which an upper bound cannot be guaranteed.

## Initial scope

- Target a statically linked kernel built for `x86_64-unknown-none` with
  `panic=abort`.
- Analyze the final ELF to be distributed and metadata from the same build.
  Record the toolchain, optimization, LTO, and other settings, and repeat the
  analysis whenever the build changes.
- Start with acyclic call graphs consisting of direct calls. Include `core`,
  compiler builtins, and external code in the analysis when they are reachable.

## Implementation steps

1. **Extract information:** Generate `.stack_sizes` with `-Z emit-stack-sizes`
   and preserve it in the linker. Associate function addresses, symbols, and
   stack usage.
2. **Analyze calls and stack usage:** Inspect calls, branches, and stack pointer
   changes in the final machine code. Account for return addresses, saved
   registers, alignment, and stack space for call arguments without omitting
   any usage or double-counting usage already covered by metadata.
3. **Calculate upper bounds:** Follow call paths that can be active
   simultaneously from each entry point, and report the upper bound and its
   path. Take the maximum for sequential calls. For actual tail calls, account
   for whether the frame is released.
4. **Check budgets:** Compare the result with each stack's usable capacity.
   Use the capacity of the 64KiB slots in the [memory layout plan](memory-layout.md),
   excluding guard pages and reserved space, as the budget.

Use `.llvm.callgraph` as supplementary information. In an experiment with
the current toolchain, indirect call information was missing, so an empty
list must not be taken to mean that there are no calls.

## Analysis limitations and extensions

- In the initial version, treat unresolved indirect calls, recursion without a
  depth bound, dynamic stack allocation, assembly that cannot be analyzed, and
  missing metadata as cases that cannot be analyzed. Do not treat missing
  usage information as zero.
- Later, support verified specifications for possible indirect call targets,
  recursion depths, and assembly stack usage. Identify the assumptions in
  results that depend on these specifications.
- Model the hardware save costs of interrupts and exceptions, nesting limits,
  entry code, and stack switching separately. Until these are included, results
  are limited to upper bounds for ordinary function call paths.
- Conservative handling of branches may produce an upper bound larger than
  the actual maximum.

## Results and validation

Classify results as **upper bound verified**, **budget check failed**, or
**unable to analyze**. Distinguish a computed upper bound exceeding the budget
from proof that an actual overflow occurs.

During implementation, compare machine code and analysis results using
examples of direct, sequential, and tail calls, recursion, indirect calls,
assembly, and missing information. Assessing the safety of the entire kernel
also requires the interrupt and exception models.

## References

- [Rust: emit-stack-sizes](https://doc.rust-lang.org/nightly/unstable-book/compiler-flags/emit-stack-sizes.html)
- [LLVM: scope of per-function stack size information](https://llvm.org/docs/CodeGenerator.html#emitting-function-stack-size-information)
- [cargo-call-stack: existing implementation and analysis limitations](https://github.com/japaric/cargo-call-stack)

Written by Codex, GPT-6-Astra xhigh.
