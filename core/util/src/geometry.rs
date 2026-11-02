#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Point<T> {
    pub x: T,
    pub y: T,
}

impl<T> Point<T> {
    pub const fn new(x: T, y: T) -> Self {
        Self { x, y }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scale<T> {
    pub width: T,
    pub height: T,
}

impl<T> Scale<T> {
    pub const fn new(width: T, height: T) -> Self {
        Self { width, height }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect<T> {
    x: T,
    y: T,
    width: T,
    height: T,
}

impl Rect<usize> {
    pub const fn new(x: usize, y: usize, width: usize, height: usize) -> Option<Self> {
        if x.checked_add(width).is_none() || y.checked_add(height).is_none() {
            return None;
        }

        Some(Self {
            x,
            y,
            width,
            height,
        })
    }

    /// 우측/하단 변의 좌표 유효성을 확인하지 않고 직사각형을 생성합니다.
    ///
    /// # Safety
    ///
    /// `x + width`와 `y + height`는 모두 `usize` 범위에서의 오버플로를 일으키지 않아야 합니다.
    /// 이것은 `right`와 `bottom`에 주어지는 불변식을 보존합니다.
    pub const unsafe fn new_unchecked(x: usize, y: usize, width: usize, height: usize) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub const fn from_origin_size(origin: Point<usize>, size: Scale<usize>) -> Option<Self> {
        Self::new(origin.x, origin.y, size.width, size.height)
    }

    pub fn from_corners(p1: Point<usize>, p2: Point<usize>) -> Option<Self> {
        let x = p1.x.min(p2.x);
        let y = p1.y.min(p2.y);
        let right = p1.x.max(p2.x);
        let bottom = p1.y.max(p2.y);

        Self::new(x, y, right - x, bottom - y)
    }

    pub const fn x(self) -> usize {
        self.x
    }

    pub const fn y(self) -> usize {
        self.y
    }

    pub const fn width(self) -> usize {
        self.width
    }

    pub const fn height(self) -> usize {
        self.height
    }

    pub const fn left(self) -> usize {
        self.x
    }

    pub const fn top(self) -> usize {
        self.y
    }

    pub const fn right(self) -> usize {
        // `new`는 이 합이 오버플로가 일어나지 않음을 보장한다.
        self.x + self.width
    }

    pub const fn bottom(self) -> usize {
        // `new`는 이 합이 오버플로가 일어나지 않음을 보장한다.
        self.y + self.height
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridPosition {
    pub col: usize,
    pub row: usize,
}

impl GridPosition {
    pub const fn new(col: usize, row: usize) -> Self {
        Self { col, row }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridSize {
    pub cols: usize,
    pub rows: usize,
}

impl GridSize {
    pub const fn new(cols: usize, rows: usize) -> Self {
        Self { cols, rows }
    }

    pub const fn contains(&self, position: GridPosition) -> bool {
        position.col < self.cols && position.row < self.rows
    }

    /// 그리드의 한 셀의 크기를 받아 해당 그리드가 가지는 전체 크기를 반환합니다.
    ///
    /// # Panics
    /// 해당 그리드가 가지는 전체 크기가 `(usize, usize)` 범위를 초과한다면 패닉을 일으킵니다
    pub const fn pixel_size(&self, cell_size: Scale<usize>) -> Scale<usize> {
        Scale {
            width: self.cols * cell_size.width,
            height: self.rows * cell_size.height,
        }
    }
}
