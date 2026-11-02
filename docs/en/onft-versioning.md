# ONFT architecture and versioning policy

[한국어](../ko/onft-versioning.md)

Last updated: before the first commit

This document defines the design policy and target structure of ONFT.

## 1. Role and scope

ONFT (Onion Font) is the only font file format family interpreted directly by
the kernel. Fonts used by the kernel are supplied in an ONFT format supported
by the intended consumer.

The `onft` module in the `core/font` crate collects parser implementations for ONFT major versions.
Each major may serve a different purpose and use a different representation.
It does not necessarily replace another major or include all of its features.

A higher major number does not indicate superiority, a recommendation to use
it, or the retirement of earlier majors. Consumers select a major according
to their required capabilities and implementation costs. Support and retirement
are decided and documented separately for each major.

## 2. Meaning of versions

File format versions use `major.minor` notation. `v1` denotes the major 1
format family, while `1.0` denotes a specific file format within that family.
File format versions and Cargo package versions are managed separately.

### Major

A change that is difficult to accommodate while preserving a family's file
interpretation and usage contract is defined as a separate major implementation.
Binary compatibility and identical public APIs across majors are not guaranteed.

Rewriting or optimizing a parser does not by itself require a file format
version change if the format and its interpretation remain the same. Adding
a major for a new purpose does not prevent existing majors from being
maintained and extended independently.

### Minor

A format extension increments the minor if it can be supported by extending
the same major's parser while preserving the meaning of existing files and
compatibility with existing consumer code. The latest parser for a major must
continue to interpret valid files from that major's previously defined minors.

Add support to the existing major module rather than introducing a separate
public parser module for each minor. Each minor specification must state its
added features and validation rules. Defining previously forbidden field values
in a new minor does not relax validation for files declaring an older minor.

## 3. Compatibility direction and support range

Each major implementation declares the highest minor it supports. New parsers
are required to support older files; older parsers are not assumed to interpret
future files.

The following examples illustrate compatibility rules. They do not define the
formats or features of `1.1`, `1.2`, `1.3`, or `2.0`.

| Parser support           | Input file          | Behavior                                                     |
| ------------------------ | ------------------- | ------------------------------------------------------------ |
| Major 1, through minor 2 | `1.0`, `1.1`, `1.2` | Validate and support according to each minor's specification |
| Major 1, through minor 2 | `1.3`               | Reject as an unsupported minor                               |
| Major 1                  | `2.0`               | Reject as an unsupported major                               |

Reject unknown flags, reserved fields, and extension data unless explicitly
allowed by the specification for the declared file version. Matching the major
alone is not sufficient to accept a new minor. Changing the declared format
version is not assumed to convert a file between majors.

## 4. Binary version encoding

Files of every major share the following 6-byte prefix. Each major and minor
specification defines the remaining header and data layout.

| Offset | Size | Type       | Field   | Meaning            |
| -----: | ---: | ---------- | ------- | ------------------ |
| `0x00` |    4 | byte array | `magic` | ASCII bytes `ONFT` |
| `0x04` |    1 | `u8`       | `major` | Major number       |
| `0x05` |    1 | `u8`       | `minor` | Minor number       |

Each number is stored as an integer from 0 to 255. Interpret the major and
minor separately, rather than comparing them as a decimal fraction or a single
integer. The byte order is always major followed by minor.

## 5. Crate and module organization

Each major implementation lives in a separate module as shown below.
`N` denotes the major number.

```text
core/font/
  src/
    lib.rs
    bitmap.rs
    onft/
      mod.rs
      vN/
        mod.rs
```

Public module paths explicitly name the major, such as `font::onft::v1` and
`font::onft::v2`. Here, `font` refers to the crate name; a consumer's Cargo dependency
alias, if any, determines the first component of the path. Do not hide the
selection behind a default version or an automatically changing latest alias.

Each module handles parsing, validation, and glyph access for its major.
Truly common operations, such as version identification, may be shared without
assuming the internal data layout of another major.

Common interfaces in `core/font`, such as `BitmapFont` and `BitmapGlyph`, may
be shared by implementations with compatible representations. Future majors
are not all required to implement a bitmap interface. Rendering code that
uses only common interfaces need not reference a specific ONFT major directly.

## 6. Format specifications

Each format specification states its target `major.minor`, data layout, and
validation rules. For example, the [ONFT 1.0 specification](onft-font-v1.md)
defines the rules for 1.0 files. Adding a new version leaves existing
specifications as the definitions of their respective versions.
