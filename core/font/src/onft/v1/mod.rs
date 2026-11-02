//! Borrowed, allocation-free reader for the ONFT v1 ASCII bitmap font format.
//!
//! [`OnftFont::parse`] validates the header and file length. Unused row bits,
//! row padding, and glyph padding are ignored, including nonzero padding.
//! The input bytes must have a `'static` lifetime, such as an embedded font.

use crate::bitmap::{BitmapFont, BitmapFontMetrics, BitmapGlyph};

const HEADER_SIZE: usize = 40;
const GLYPH_COUNT: usize = 128;

/// A malformed or unsupported ONFT file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnftError {
    HeaderTooShort,
    InvalidMagic,
    UnsupportedVersion,
    InvalidHeaderSize,
    InvalidFlags,
    InvalidReserved,
    InvalidDimensions,
    InvalidRowStride,
    InvalidBytesPerGlyph,
    InvalidGlyphCount,
    InvalidFirstCodepoint,
    InvalidGlyphDataOffset,
    InvalidGlyphDataSize,
    InvalidFileSize,
    SizeOverflow,
}

/// A validated ONFT v1 font borrowing its glyph records from the input.
#[derive(Debug, Clone, Copy)]
pub struct OnftFont {
    data: &'static [u8],
    width: usize,
    height: usize,
    row_stride: usize,
    bytes_per_glyph: usize,
}

impl OnftFont {
    /// Parse an entire ONFT v1 file, rejecting truncated or trailing data.
    ///
    /// The input must be available for the program's entire lifetime.
    /// All required v1 constraints are checked. Padding contents are ignored.
    pub fn parse(bytes: &'static [u8]) -> Result<Self, OnftError> {
        let header = bytes.get(..HEADER_SIZE).ok_or(OnftError::HeaderTooShort)?;

        if &header[0x00..0x04] != b"ONFT" {
            return Err(OnftError::InvalidMagic);
        }
        if header[0x04] != 1 || header[0x05] != 0 {
            return Err(OnftError::UnsupportedVersion);
        }
        if usize::from(read_u16(&header[0x06..0x08])) != HEADER_SIZE {
            return Err(OnftError::InvalidHeaderSize);
        }
        if read_u32(&header[0x08..0x0c]) != 0 {
            return Err(OnftError::InvalidFlags);
        }

        let width = usize::from(read_u16(&header[0x0c..0x0e]));
        let height = usize::from(read_u16(&header[0x0e..0x10]));
        let row_stride = usize::from(read_u16(&header[0x10..0x12]));
        if width == 0 || height == 0 {
            return Err(OnftError::InvalidDimensions);
        }
        if read_u16(&header[0x12..0x14]) != 0 {
            return Err(OnftError::InvalidReserved);
        }
        if read_u32(&header[0x14..0x18]) != 128 {
            return Err(OnftError::InvalidGlyphCount);
        }
        if read_u32(&header[0x18..0x1c]) != 0 {
            return Err(OnftError::InvalidFirstCodepoint);
        }

        let bytes_per_glyph =
            usize::try_from(read_u32(&header[0x1c..0x20])).map_err(|_| OnftError::SizeOverflow)?;
        if read_u32(&header[0x20..0x24]) != 40 {
            return Err(OnftError::InvalidGlyphDataOffset);
        }
        let glyph_data_size =
            usize::try_from(read_u32(&header[0x24..0x28])).map_err(|_| OnftError::SizeOverflow)?;

        let minimum_row_stride = width.checked_add(7).ok_or(OnftError::SizeOverflow)? / 8;
        if row_stride < minimum_row_stride {
            return Err(OnftError::InvalidRowStride);
        }
        let minimum_bytes_per_glyph = row_stride
            .checked_mul(height)
            .ok_or(OnftError::SizeOverflow)?;
        if bytes_per_glyph < minimum_bytes_per_glyph {
            return Err(OnftError::InvalidBytesPerGlyph);
        }
        let expected_data_size = GLYPH_COUNT
            .checked_mul(bytes_per_glyph)
            .ok_or(OnftError::SizeOverflow)?;
        if glyph_data_size != expected_data_size {
            return Err(OnftError::InvalidGlyphDataSize);
        }
        let expected_file_size = HEADER_SIZE
            .checked_add(glyph_data_size)
            .ok_or(OnftError::SizeOverflow)?;
        if bytes.len() != expected_file_size {
            return Err(OnftError::InvalidFileSize);
        }

        Ok(Self {
            data: &bytes[HEADER_SIZE..],
            width,
            height,
            row_stride,
            bytes_per_glyph,
        })
    }
}

impl BitmapFont for OnftFont {
    type Glyph<'a>
        = OnftGlyph<'a>
    where
        Self: 'a;

    fn metrics(&self) -> BitmapFontMetrics {
        BitmapFontMetrics::new(self.width, self.height)
    }

    /// Return the glyph for an ASCII character, including control characters.
    /// Characters outside ASCII return `None`; no fallback is substituted.
    fn glyph(&self, ch: char) -> Option<Self::Glyph<'_>> {
        if !ch.is_ascii() {
            return None;
        }
        let start = (ch as usize).checked_mul(self.bytes_per_glyph)?;
        let end = start.checked_add(self.bytes_per_glyph)?;

        Some(OnftGlyph {
            data: self.data.get(start..end)?,
            width: self.width,
            height: self.height,
            row_stride: self.row_stride,
        })
    }
}

/// One glyph record borrowed from a validated font.
#[derive(Debug, Clone, Copy)]
pub struct OnftGlyph<'a> {
    data: &'a [u8],
    width: usize,
    height: usize,
    row_stride: usize,
}

impl BitmapGlyph for OnftGlyph<'_> {
    /// Read a pixel from top-left coordinates, or `None` outside the glyph.
    fn pixel(&self, x: usize, y: usize) -> Option<bool> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let offset = y.checked_mul(self.row_stride)?.checked_add(x / 8)?;
        let mask = 0x80u8 >> (x % 8);
        Some((self.data.get(offset)? & mask) != 0)
    }
}

// Called only with fixed, complete field slices from the validated header.
fn read_u16(bytes: &[u8]) -> u16 {
    u16::from_le_bytes([bytes[0], bytes[1]])
}

fn read_u32(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}
