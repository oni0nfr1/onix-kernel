pub trait BitmapFont {
    type Glyph<'a>: BitmapGlyph
    where
        Self: 'a;

    fn metrics(&self) -> BitmapFontMetrics;

    fn glyph(&self, ch: char) -> Option<Self::Glyph<'_>>;
}

pub trait BitmapGlyph {
    fn pixel(&self, x: usize, y: usize) -> Option<bool>;
}

#[derive(Clone, Copy)]
pub struct BitmapFontMetrics {
    pub width: usize,
    pub height: usize,
}

impl BitmapFontMetrics {
    pub const fn new(width: usize, height: usize) -> Self {
        Self { width, height }
    }
}
