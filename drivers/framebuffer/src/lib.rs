#![no_std]

use kernel_display::{
    ChannelMask, DisplayDevice, PixelFormat, ReadableDisplayDevice, RgbFormat,
    framebuffer::FramebufferInfo,
};
use kernel_util::{
    color::Color,
    geometry::{Point, Scale},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FramebufferError {
    NullAddress,
    ZeroWidth,
    ZeroHeight,
    UnsupportedMemoryModel,
    UnsupportedBitsPerPixel,
    UnsupportedColorMask,
    InvalidColorMask,
    InvalidPitch,
    AddressMisaligned,
    SizeOverflow,
}

pub struct Framebuffer {
    address: *mut u8,
    pub width: usize,
    pub height: usize,
    pitch: usize,
    red_mask: ChannelMask,
    blue_mask: ChannelMask,
    green_mask: ChannelMask,
}

impl Framebuffer {
    const ALLOWED_BPP: u16 = 32;
    const BYTES_PER_PIXEL: usize = (Self::ALLOWED_BPP / 8) as usize;

    pub fn new(info: FramebufferInfo) -> Result<Self, FramebufferError> {
        let address = info.address;

        if address.is_null() {
            return Err(FramebufferError::NullAddress);
        }

        if info.resolution.width == 0 {
            return Err(FramebufferError::ZeroWidth);
        }

        if info.resolution.height == 0 {
            return Err(FramebufferError::ZeroHeight);
        }

        let PixelFormat::Rgb(format) = info.format else {
            return Err(FramebufferError::UnsupportedMemoryModel);
        };

        let RgbFormat {
            bpp,
            red: red_mask,
            green: green_mask,
            blue: blue_mask,
        } = format;

        if bpp != Self::ALLOWED_BPP {
            return Err(FramebufferError::UnsupportedBitsPerPixel);
        }

        let width =
            usize::try_from(info.resolution.width).map_err(|_| FramebufferError::SizeOverflow)?;
        let height =
            usize::try_from(info.resolution.height).map_err(|_| FramebufferError::SizeOverflow)?;
        let pitch = usize::try_from(info.pitch).map_err(|_| FramebufferError::SizeOverflow)?;
        let minimum_pitch = width.checked_mul(4).ok_or(FramebufferError::SizeOverflow)?;

        if pitch < minimum_pitch {
            return Err(FramebufferError::InvalidPitch);
        }

        pitch
            .checked_mul(height)
            .ok_or(FramebufferError::SizeOverflow)?;

        let alignment = align_of::<u32>();

        if (address as usize) % alignment != 0 || pitch % alignment != 0 {
            return Err(FramebufferError::AddressMisaligned);
        }

        if red_mask.size != 8 || green_mask.size != 8 || blue_mask.size != 8 {
            return Err(FramebufferError::UnsupportedColorMask);
        }

        if red_mask.shift > 24 || green_mask.shift > 24 || blue_mask.shift > 24 {
            return Err(FramebufferError::InvalidColorMask);
        }

        Ok(Self {
            address,
            width,
            height,
            pitch,
            red_mask,
            green_mask,
            blue_mask,
        })
    }

    #[inline]
    fn offset_of(&self, point: &Point<usize>) -> usize {
        point.y * self.pitch + point.x * Self::BYTES_PER_PIXEL
    }
}

impl DisplayDevice for Framebuffer {
    type DeviceError = !;

    fn encode_color(&self, color: Color) -> u32 {
        ((color.red() as u32) << self.red_mask.shift)
            | ((color.green() as u32) << self.green_mask.shift)
            | ((color.blue() as u32) << self.blue_mask.shift)
    }

    fn size(&self) -> Scale<usize> {
        Scale::new(self.width, self.height)
    }

    #[inline]
    unsafe fn put_pixel_unchecked(
        &mut self,
        point: Point<usize>,
        color: u32,
    ) -> Result<(), Self::DeviceError> {
        debug_assert!(
            point.x < self.width,
            "put_pixel_unchecked received x={} outside framebuffer width {}",
            point.x,
            self.width,
        );
        debug_assert!(
            point.y < self.height,
            "put_pixel_unchecked received y={} outside framebuffer height {}",
            point.y,
            self.height,
        );

        let offset = self.offset_of(&point);

        // SAFETY:
        // - `point.x`는 `self.width`보다 작다.
        // - `point.y`는 `self.height`보다 작다.
        unsafe {
            let pixel = self.address.add(offset).cast::<u32>();
            pixel.write_volatile(color);
        }

        Ok(())
    }
}

impl ReadableDisplayDevice for Framebuffer {
    fn decode_color(&self, color_encoded: u32) -> Color {
        const MASK: u32 = 0x11111111;

        let red = (color_encoded >> self.red_mask.shift & MASK) as u8;
        let green = (color_encoded >> self.green_mask.shift & MASK) as u8;
        let blue = (color_encoded >> self.blue_mask.shift & MASK) as u8;

        Color::rgb(red, green, blue)
    }

    unsafe fn get_pixel_unchecked(
        &self,
        point: Point<usize>,
    ) -> core::result::Result<u32, Self::DeviceError> {
        let offset = self.offset_of(&point);

        Ok(unsafe {
            let pixel = self.address.add(offset).cast::<u32>();
            pixel.read_volatile()
        })
    }
}
