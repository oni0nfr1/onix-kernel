#![no_std]

use core::fmt::Debug;

use kernel_util::{
    color::Color,
    geometry::{Point, Rect, Scale},
};

pub mod framebuffer;

pub enum PixelFormat {
    Rgb(RgbFormat),
    Unknown,
}

pub struct RgbFormat {
    pub bpp: u16,
    pub red: ChannelMask,
    pub green: ChannelMask,
    pub blue: ChannelMask,
}

impl PixelFormat {
    pub fn rgb(bpp: u16, red: ChannelMask, blue: ChannelMask, green: ChannelMask) -> Self {
        Self::Rgb(RgbFormat {
            bpp,
            red,
            green,
            blue,
        })
    }
}

pub struct ChannelMask {
    pub size: u8,
    pub shift: u8,
}

impl ChannelMask {
    pub fn new(size: u8, shift: u8) -> Self {
        Self { size, shift }
    }
}

type Result<T, E> = core::result::Result<T, DisplayError<E>>;

impl<D> From<D> for DisplayError<D>
where
    D: Debug + Clone + Copy + Eq + PartialEq,
{
    fn from(value: D) -> Self {
        Self::Device(value)
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum DisplayError<D>
where
    D: Debug + Clone + Copy + Eq + PartialEq,
{
    OutOfBounds,
    Device(D),
}

pub trait DisplayDevice {
    type DeviceError: Debug + Clone + Copy + Eq + PartialEq;

    fn size(&self) -> Scale<usize>;

    fn put_pixel(&mut self, point: Point<usize>, color: Color) -> Result<(), Self::DeviceError> {
        let size = self.size();
        if point.x >= size.width || point.y >= size.height {
            return Err(DisplayError::OutOfBounds);
        }

        let color_encoded = self.encode_color(color);

        // SAFETY: 위의 bounds check로 point의 범위 제한이 보장됨
        unsafe {
            self.put_pixel_unchecked(point, color_encoded)?;
        }

        Ok(())
    }

    fn fill_rect(&mut self, region: Rect<usize>, color: Color) -> Result<(), Self::DeviceError> {
        let size = self.size();

        let right = region.right();
        let bottom = region.bottom();

        if right > size.width || bottom > size.height {
            return Err(DisplayError::OutOfBounds);
        }

        let color_encoded = self.encode_color(color);

        for y in region.y()..bottom {
            for x in region.x()..right {
                // SAFETY: 위의 region 범위 체크로 region 안의 모든 픽셀이 디스플레이 안의 유효한 픽셀 위치임.
                unsafe {
                    self.put_pixel_unchecked(Point::new(x, y), color_encoded)?;
                }
            }
        }

        Ok(())
    }

    fn fill(&mut self, color: Color) -> core::result::Result<(), Self::DeviceError> {
        let color_encoded = self.encode_color(color);
        let size = self.size();

        for y in 0..size.height {
            for x in 0..size.width {
                // SAFETY: 루프 범위가 디스플레이 크기로 제한되어 있다
                unsafe {
                    self.put_pixel_unchecked(Point::new(x, y), color_encoded)?;
                }
            }
        }

        Ok(())
    }

    fn encode_color(&self, color: Color) -> u32;

    unsafe fn put_pixel_unchecked(
        &mut self,
        point: Point<usize>,
        color: u32,
    ) -> core::result::Result<(), Self::DeviceError>;
}

pub trait ReadableDisplayDevice: DisplayDevice {
    fn get_pixel(&self, point: Point<usize>) -> Result<Color, Self::DeviceError> {
        let size = self.size();

        if point.x >= size.width || point.y >= size.height {
            return Err(DisplayError::OutOfBounds);
        }

        // SAFETY: 위의 bounds check로 point의 범위 제한이 보장됨
        let color_encoded = unsafe { self.get_pixel_unchecked(point)? };

        Ok(self.decode_color(color_encoded))
    }

    fn copy_rect(
        &mut self,
        source: Rect<usize>,
        destination: Point<usize>,
    ) -> Result<(), Self::DeviceError> {
        let src_right = source.right();
        let src_bottom = source.bottom();

        let dest_right = destination
            .x
            .checked_add(source.width())
            .ok_or(DisplayError::OutOfBounds)?;
        let dest_bottom = destination
            .y
            .checked_add(source.height())
            .ok_or(DisplayError::OutOfBounds)?;

        let size = self.size();

        if src_right > size.width
            || src_bottom > size.height
            || dest_right > size.width
            || dest_bottom > size.height
        {
            return Err(DisplayError::OutOfBounds);
        }

        let rows_reversed = destination.y > source.y();
        let cols_reversed = destination.x > source.x();

        for row_index in 0..source.height() {
            let row = if rows_reversed {
                source.height() - 1 - row_index
            } else {
                row_index
            };

            for col_index in 0..source.width() {
                let col = if cols_reversed {
                    source.width() - 1 - col_index
                } else {
                    col_index
                };

                let src = Point::new(source.x() + col, source.y() + row);
                let dst = Point::new(destination.x + col, destination.y + row);

                // SAFETY: source 영역은 위의 검사를 통해 디스플레이 영역 내에 있다.
                let color_encoded = unsafe { self.get_pixel_unchecked(src)? };

                // SAFETY:
                // - destination 영역은 위의 검사를 통해 디스플레이 영역 내에 있다.
                // - source와 destination 영역의 겹치는 부분은 복사 방향을 조절하여 아직 읽지 않은 픽셀을 덮어쓰지 않는다.
                unsafe {
                    self.put_pixel_unchecked(dst, color_encoded)?;
                }
            }
        }

        Ok(())
    }

    fn decode_color(&self, color_encoded: u32) -> Color;

    unsafe fn get_pixel_unchecked(
        &self,
        point: Point<usize>,
    ) -> core::result::Result<u32, Self::DeviceError>;
}
