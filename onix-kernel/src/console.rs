//! 부팅 과정의 로그를 텍스트 화면에 출력하는 콘솔.

use core::fmt::{self, Debug, Write};

use kernel_display::ReadableDisplayDevice;
use kernel_screen::text::{ScrollableTextScreen, TextScreen, TextScreenError, basic::BasicTextScreen};
use kernel_util::{color::Color, geometry::GridPosition};

/// 텍스트 화면의 왼쪽 위부터 차례로 글자를 쓰는 부팅 콘솔이다.
///
/// 커널 메모리 할당기와 메인 콘솔을 구현하기 전까지 임시로 사용한다.
///
/// 줄 끝을 넘거나 `\n`을 만나면 다음 줄로 넘어가고, 마지막 줄을 넘으면 화면을 한 줄
/// 위로 스크롤한다. 폰트에 없는 글자는 `?`로 대신 출력한다.
pub(super) struct BootConsole<D>
where
    D: ReadableDisplayDevice<DeviceError = !>,
{
    screen: BasicTextScreen<D>,
    /// 다음 글자를 쓸 위치. 그리드가 비어 있지 않으면 행은 항상 그리드 안에 있고,
    /// 열은 줄 끝까지 쓴 직후에 한해 열 수와 같을 수 있다(다음 글자를 쓸 때 줄을 바꾼다).
    cursor: GridPosition,
    foreground: Color,
    background: Color,
}

impl<D> BootConsole<D>
where
    D: ReadableDisplayDevice<DeviceError = !>,
{
    const DEFAULT_FOREGROUND: Color = Color::WHITE;
    const BACKGROUND: Color = Color::BLACK;

    /// 화면 전체를 배경색으로 지우고 커서를 왼쪽 위에 둔다.
    pub(super) fn new(mut screen: BasicTextScreen<D>) -> Self {
        screen.clear(Self::BACKGROUND);
        Self {
            screen,
            cursor: GridPosition::new(0, 0),
            foreground: Self::DEFAULT_FOREGROUND,
            background: Self::BACKGROUND,
        }
    }

    /// 이후에 쓰는 글자의 색을 바꾼다.
    pub(super) fn set_foreground(&mut self, color: Color) {
        self.foreground = color;
    }

    /// 검사 결과를 한 줄로 출력한다.
    ///
    /// 성공하면 `{label} - OK`를, 실패하면 `{label} - FAILED ({error:?})`를 출력한다.
    /// `OK`는 초록색, `FAILED`는 빨간색으로 표시한다.
    pub(super) fn report<E: Debug>(&mut self, label: &str, result: Result<(), E>) {
        // BootConsole의 write_str은 실패하지 않으므로 아래 쓰기의 결과는 무시한다.
        let _ = write!(self, "{label} - ");
        match result {
            Ok(()) => {
                self.set_foreground(Color::GREEN);
                let _ = self.write_str("OK");
                self.set_foreground(Self::DEFAULT_FOREGROUND);
            }
            Err(error) => {
                self.set_foreground(Color::RED);
                let _ = self.write_str("FAILED");
                self.set_foreground(Self::DEFAULT_FOREGROUND);
                let _ = write!(self, " ({error:?})");
            }
        }
        self.new_line();
    }

    /// 커서 위치에 글자 하나를 쓰고 커서를 옮긴다.
    fn put_char(&mut self, ch: char) {
        let size = self.screen.size();
        if size.cols == 0 || size.rows == 0 {
            return;
        }

        if ch == '\n' {
            self.new_line();
            return;
        }
        if self.cursor.col >= size.cols {
            self.new_line();
        }

        let result = self
            .screen
            .put_char(self.cursor, ch, self.foreground, self.background);
        if result == Err(TextScreenError::GlyphNotFound) {
            // 대체 글자도 폰트에 없다면 그 칸은 비워 둔다.
            let _ = self
                .screen
                .put_char(self.cursor, '?', self.foreground, self.background);
        }
        self.cursor.col += 1;
    }

    /// 커서를 다음 줄의 처음으로 옮긴다. 마지막 줄이었다면 화면을 한 줄 스크롤한다.
    fn new_line(&mut self) {
        self.cursor.col = 0;
        if self.cursor.row + 1 < self.screen.size().rows {
            self.cursor.row += 1;
        } else {
            self.screen.scroll(1, self.background);
        }
    }
}

impl<D> fmt::Write for BootConsole<D>
where
    D: ReadableDisplayDevice<DeviceError = !>,
{
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for ch in s.chars() {
            self.put_char(ch);
        }
        Ok(())
    }
}
