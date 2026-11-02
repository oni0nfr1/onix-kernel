use font::bitmap::{BitmapFont, BitmapGlyph};
use font::onft::v1::{OnftError, OnftFont};

// The complete 8x16 header from docs/en/onft-font-v1.md, followed by blank glyphs.
fn example_font() -> Vec<u8> {
    let mut bytes = vec![
        0x4f, 0x4e, 0x46, 0x54, 0x01, 0x00, 0x28, 0x00, 0x00, 0x00, 0x00, 0x00, 0x08, 0x00, 0x10,
        0x00, 0x01, 0x00, 0x00, 0x00, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x00,
        0x00, 0x00, 0x28, 0x00, 0x00, 0x00, 0x00, 0x08, 0x00, 0x00,
    ];
    bytes.resize(2088, 0);
    bytes
}

// Keep completed fixtures alive for the test process to satisfy the parser's
// static input contract without changing bytes after parsing.
fn into_static(bytes: Vec<u8>) -> &'static [u8] {
    Box::leak(bytes.into_boxed_slice())
}

fn set_u16(bytes: &mut [u8], offset: usize, value: u16) {
    bytes[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
}

fn set_u32(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

#[test]
fn reads_spec_example_pixels_and_bounds() {
    let mut bytes = example_font();
    let start = 40 + usize::from(b'A') * 16;
    bytes[start] = 0x81;
    bytes[start + 1] = 0x7e;
    bytes[start + 15] = 0x01;

    let font = OnftFont::parse(into_static(bytes)).unwrap();
    assert_eq!(font.metrics().width(), 8);
    assert_eq!(font.metrics().height(), 16);
    let glyph = font.glyph('A').unwrap();
    for x in 0..8 {
        assert_eq!(glyph.pixel(x, 0), Some(x == 0 || x == 7));
        assert_eq!(glyph.pixel(x, 1), Some((1..7).contains(&x)));
        assert_eq!(glyph.pixel(x, 2), Some(false));
    }
    assert_eq!(glyph.pixel(7, 15), Some(true));
    for (x, y) in [(8, 0), (0, 16), (usize::MAX, 0), (0, usize::MAX)] {
        assert_eq!(glyph.pixel(x, y), None);
    }
}

#[test]
fn maps_every_ascii_character_including_controls_without_fallback() {
    let mut bytes = example_font();
    for code in 0u8..128 {
        bytes[40 + usize::from(code) * 16] = code;
    }
    let font = OnftFont::parse(into_static(bytes)).unwrap();
    for code in 0u8..128 {
        let glyph = font.glyph(char::from(code)).unwrap();
        for x in 0..8 {
            assert_eq!(glyph.pixel(x, 0), Some(code & (0x80 >> x) != 0));
        }
    }
    for ch in ['\u{80}', 'é', '한', '🧅', char::MAX] {
        assert!(font.glyph(ch).is_none());
    }
}

#[test]
fn skips_row_and_glyph_padding_and_unused_bits() {
    let mut bytes = example_font();
    set_u16(&mut bytes, 0x0c, 9);
    set_u16(&mut bytes, 0x0e, 2);
    set_u16(&mut bytes, 0x10, 4);
    set_u32(&mut bytes, 0x1c, 11);
    set_u32(&mut bytes, 0x24, 128 * 11);
    bytes.resize(40 + 128 * 11, 0);
    for record in bytes[40..].chunks_exact_mut(11) {
        // Two 9-pixel rows, each with two padding bytes, then glyph padding.
        record.copy_from_slice(&[0x80, 0x80, 0, 0, 0x01, 0x00, 0, 0, 0, 0, 0]);
    }
    for nonzero_padding in [false, true] {
        if nonzero_padding {
            for record in bytes[40..].chunks_exact_mut(11) {
                record[1] |= 0x7f;
                record[5] |= 0x7f;
                record[2..4].fill(0xff);
                record[6..11].fill(0xff);
            }
        }
        let font = OnftFont::parse(into_static(bytes.clone())).unwrap();
        for code in 0u8..128 {
            let glyph = font.glyph(char::from(code)).unwrap();
            for x in 0..9 {
                assert_eq!(glyph.pixel(x, 0), Some(x == 0 || x == 8));
                assert_eq!(glyph.pixel(x, 1), Some(x == 7));
            }
            assert_eq!(glyph.pixel(9, 0), None);
            assert_eq!(glyph.pixel(0, 2), None);
        }
    }
}

#[test]
fn rejects_invalid_header_fields() {
    for (offset, value) in [(0x04, 2), (0x05, 1)] {
        let mut bytes = example_font();
        bytes[offset] = value;
        assert_eq!(
            OnftFont::parse(into_static(bytes)).unwrap_err(),
            OnftError::UnsupportedVersion
        );
    }
    for (offset, value, error) in [
        (0x06, 41, OnftError::InvalidHeaderSize),
        (0x0c, 0, OnftError::InvalidDimensions),
        (0x0e, 0, OnftError::InvalidDimensions),
        (0x10, 0, OnftError::InvalidRowStride),
        (0x12, 0x0100, OnftError::InvalidReserved),
    ] {
        let mut bytes = example_font();
        set_u16(&mut bytes, offset, value);
        assert_eq!(OnftFont::parse(into_static(bytes)).unwrap_err(), error);
    }
    for (offset, value, error) in [
        (0x00, 0, OnftError::InvalidMagic),
        (0x08, 0x8000_0000, OnftError::InvalidFlags),
        (0x14, 127, OnftError::InvalidGlyphCount),
        (0x14, 129, OnftError::InvalidGlyphCount),
        (0x18, 1, OnftError::InvalidFirstCodepoint),
        (0x1c, 15, OnftError::InvalidBytesPerGlyph),
        (0x20, 39, OnftError::InvalidGlyphDataOffset),
        (0x20, 41, OnftError::InvalidGlyphDataOffset),
        (0x24, 2047, OnftError::InvalidGlyphDataSize),
        (0x24, 2049, OnftError::InvalidGlyphDataSize),
    ] {
        let mut bytes = example_font();
        set_u32(&mut bytes, offset, value);
        assert_eq!(OnftFont::parse(into_static(bytes)).unwrap_err(), error);
    }
    let mut bytes = example_font();
    set_u16(&mut bytes, 0x0c, 9);
    assert_eq!(
        OnftFont::parse(into_static(bytes)).unwrap_err(),
        OnftError::InvalidRowStride
    );
}

#[test]
fn rejects_every_truncation_and_trailing_data() {
    let bytes = into_static(example_font());
    for length in 0..bytes.len() {
        let error = if length < 40 {
            OnftError::HeaderTooShort
        } else {
            OnftError::InvalidFileSize
        };
        assert_eq!(OnftFont::parse(&bytes[..length]).unwrap_err(), error);
    }
    let mut bytes = example_font();
    bytes.push(0);
    assert_eq!(
        OnftFont::parse(into_static(bytes)).unwrap_err(),
        OnftError::InvalidFileSize
    );
}

#[test]
fn rejects_wrapped_glyph_data_size() {
    let mut bytes = example_font();
    // A u32 multiplication would wrap to 2048 and match the actual file.
    set_u32(&mut bytes, 0x1c, 0x0200_0010);
    let error = OnftFont::parse(into_static(bytes)).unwrap_err();
    if usize::BITS <= 32 {
        assert_eq!(error, OnftError::SizeOverflow);
    } else {
        assert_eq!(error, OnftError::InvalidGlyphDataSize);
    }
}

#[test]
fn reads_little_endian_dimensions_from_unaligned_input() {
    let mut bytes = example_font();
    set_u16(&mut bytes, 0x0c, 257);
    set_u16(&mut bytes, 0x0e, 1);
    set_u16(&mut bytes, 0x10, 33);
    set_u32(&mut bytes, 0x1c, 33);
    set_u32(&mut bytes, 0x24, 128 * 33);
    bytes.resize(40 + 128 * 33, 0);
    bytes[40 + 32] = 0x80;
    bytes.insert(0, 0);

    let bytes = into_static(bytes);
    let font = OnftFont::parse(&bytes[1..]).unwrap();
    assert_eq!(font.metrics().width(), 257);
    assert_eq!(font.metrics().height(), 1);
    assert_eq!(font.glyph('\0').unwrap().pixel(256, 0), Some(true));
}
