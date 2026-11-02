use kernel_display::{DisplayDevice, DisplayError, ReadableDisplayDevice};
use kernel_font::{
    bitmap::{BitmapFont, BitmapFontMetrics, BitmapGlyph},
    onft::v1::OnftFont,
};
use kernel_util::{
    color::Color,
    geometry::{GridPosition, GridSize, Point, Rect, Scale},
};

use super::{ScrollableTextScreen, TextScreen, TextScreenError};

pub enum UncheckedPutCharError {
    GlyphNotFound,
}

impl From<UncheckedPutCharError> for TextScreenError {
    fn from(value: UncheckedPutCharError) -> Self {
        match value {
            UncheckedPutCharError::GlyphNotFound => Self::GlyphNotFound,
        }
    }
}

impl From<DisplayError<!>> for TextScreenError {
    fn from(value: DisplayError<!>) -> Self {
        match value {
            DisplayError::OutOfBounds => Self::OutOfBounds,
            DisplayError::Device(_) => unreachable!(),
        }
    }
}

/// ONFT v1 폰트를 기반으로 하여 고정 크기 그리드 셀 위에 글자를 그리는 텍스트 화면.
pub struct BasicTextScreen<D>
where
    D: DisplayDevice,
{
    display: D,
    font: OnftFont,
    grid_size: GridSize,
    cell_size: Scale<usize>,
}

impl<D> BasicTextScreen<D>
where
    D: DisplayDevice<DeviceError = !>,
{
    pub fn new(display: D, font: OnftFont) -> Self {
        let BitmapFontMetrics {
            width: font_width,
            height: font_height,
        } = font.metrics();

        let Scale {
            width: display_width,
            height: display_height,
        } = display.size();

        // font_height, font_height는 0이 아니다.
        // v1::OnftFont는 글리프의 폭 또는 높이가 0이 아님을 생성 불변식으로 보장한다.
        let grid_size = GridSize::new(display_width / font_width, display_height / font_height);

        let cell_size = Scale::new(font_width, font_height);

        Self {
            display,
            font,
            grid_size,
            cell_size,
        }
    }

    pub fn display(&self) -> &D {
        &self.display
    }

    pub fn display_mut(&mut self) -> &mut D {
        &mut self.display
    }

    pub fn into_display(self) -> D {
        self.display
    }

    /// Color를 받아 이 텍스트 스크린에서 즉시 사용할 수 있는 미리 인코딩된 u32 색상 데이터를 반환한다.
    pub fn encode_color(&self, color: Color) -> u32 {
        self.display.encode_color(color)
    }

    /// ONFT v1 글리프를 텍스트 스크린의 지정된 위치에 표시한다.
    /// 이 함수는 폰트 글리프 존재 여부 테스트는 진행하나, 글자의 출력 위치의 범위 확인은 진행하지 않는 hot path용 최적화 API이다.
    ///
    /// 색상 파라미터는 반드시 이 텍스트 스크린 구조체의 색상 표현형식과 같은 방식으로 인코딩된 u32로 제공되어야 한다.
    /// 그렇지 않을 경우 BasicTextScreen이 소유한 내부 디스플레이 형식이 색상을 잘못된 방식으로 해석하여 의도하지 않은 색상이 출력될 수 있다.
    ///
    /// # Safety
    /// 글자를 출력하는 위치는 텍스트 스크린 그리드의 내부에 있어야 한다.
    pub unsafe fn put_char_unchecked(
        &mut self,
        position: GridPosition,
        ch: char,
        foreground_encoded: u32,
        background_encoded: u32,
    ) -> Result<(), UncheckedPutCharError> {
        let Some(glyph) = self.font.glyph(ch) else {
            return Err(UncheckedPutCharError::GlyphNotFound);
        };

        let metrics = self.font.metrics();

        // 호출자 안전 계약에 의해 이 픽셀 위치는 텍스트 그리드 내부의 특정 유효한 셀의 왼쪽 위 픽셀 위치임이 보장된다.
        let cell_pos = Point::new(
            position.col * self.cell_size.width,
            position.row * self.cell_size.height,
        );

        for glyph_y in 0..metrics.height {
            for glyph_x in 0..metrics.width {
                let color_encoded = match glyph.pixel(glyph_x, glyph_y) {
                    Some(true) => foreground_encoded,
                    Some(false) => background_encoded,
                    // ONFT v1 글리프는 항상 폰트 전체의 metrics와 일치하는 직사각형 범위만큼의 크기를 가진다.
                    None => unreachable!(),
                };

                // - glyph_x, glyph_y는 각각 글리프 하나, 즉 한 텍스트 셀 영역에 포함되므로 `pixel_pos`는 텍스트 그리드상 유효한 픽셀 위치이다.
                // - BasicTextScreen의 내부 불변식에 의해 텍스트 스크린의 내부 디스플레이 크기는 텍스트 그리드 전체를 완전히 포함한다.
                // - 따라서 pixel_pos는 `self.display` 내의 유효한 픽셀 위치이며, 동시에 `usize` 공간 내에 존재하여 덧셈 오버플로가 일어나지 않는다.
                let pixel_pos = Point::new(cell_pos.x + glyph_x, cell_pos.y + glyph_y);

                // SAFETY: `pixel_pos`는 디스플레이 내의 유효한 픽셀 위치이다.
                unsafe {
                    self.display.put_pixel_unchecked(pixel_pos, color_encoded);
                }
            }
        }

        Ok(())
    }

    fn fill_grid(&mut self, color: Color) {
        let grid_rect = Rect::from_origin_size(
            Point::new(0, 0),
            self.grid_size.pixel_size(self.cell_size),
        ).expect("pixel-scale text screen grid size should not exceed usize range");

        self.display.fill_rect(grid_rect, color)
            .expect("text screen grid should not exceed display bounds");
    }
}

impl<D> TextScreen for BasicTextScreen<D>
where
    D: DisplayDevice<DeviceError = !>,
{
    fn size(&self) -> GridSize {
        self.grid_size
    }

    fn put_char(
        &mut self,
        position: GridPosition,
        ch: char,
        foreground: Color,
        background: Color,
    ) -> Result<(), TextScreenError> {
        if !self.grid_size.contains(position) {
            return Err(TextScreenError::OutOfBounds);
        }

        let foreground_encoded = self.encode_color(foreground);
        let background_encoded = self.encode_color(background);

        // SAFETY: 위의 검사로 `position`은 텍스트 스크린 그리드 안의 유효한 위치임이 확인된다.
        unsafe {
            self.put_char_unchecked(position, ch, foreground_encoded, background_encoded)?;
        }

        Ok(())
    }

    fn fill_cell(&mut self, position: GridPosition, color: Color) -> Result<(), TextScreenError> {
        let cell_rect = unsafe {
            Rect::new_unchecked(
                position.col * self.cell_size.width,
                position.row * self.cell_size.height,
                self.cell_size.width,
                self.cell_size.height,
            )
        };

        self.display.fill_rect(cell_rect, color)?;

        Ok(())
    }

    fn clear(&mut self, color: Color) {
        self.display.fill(color);
    }
}

impl<D> ScrollableTextScreen for BasicTextScreen<D>
where
    D: ReadableDisplayDevice<DeviceError = !>,
{
    fn scroll(&mut self, rows: isize, erase_color: Color) {
        let row_count = rows.unsigned_abs().min(self.grid_size.rows);
        if row_count == 0 {
            return;
        }
        if row_count == self.grid_size.rows {
            self.fill_grid(erase_color);
            return;
        }

        let grid_height = self.grid_size.rows * self.cell_size.height;
        let grid_width = self.grid_size.cols * self.cell_size.width;

        let pixel_rows = row_count * self.cell_size.height;
        let retained_height = grid_height - pixel_rows;

        let (source, destination, exposed) = if rows > 0 {
            (
                Rect::new(0, pixel_rows, grid_width, retained_height)
                    .expect("pixel-scale text screen grid size should not exceed usize range"),
                Point::new(0usize, 0usize),
                Rect::new(0, retained_height, grid_width, pixel_rows)
                    .expect("pixel-scale text screen grid size should not exceed usize range"),
            )
        } else {
            (
                Rect::new(0, 0, grid_width, retained_height)
                    .expect("pixel-scale text screen grid size should not exceed usize range"),
                Point::new(0usize, pixel_rows),
                Rect::new(0, 0, grid_width, pixel_rows)
                    .expect("pixel-scale text screen grid size should not exceed usize range"),
            )
        };

        let copy_result = self.display.copy_rect(source, destination);
        debug_assert!(
            copy_result.is_ok(),
            "scroll copy must remain inside the text grid: source={source:?}, destination={destination:?}, result={copy_result:?}",
        );

        let fill_result = self.display.fill_rect(exposed, erase_color);
        debug_assert!(
            fill_result.is_ok(),
            "scroll-exposed region {exposed:?} must fit inside the owned framebuffer, got {fill_result:?}",
        );
    }
}
