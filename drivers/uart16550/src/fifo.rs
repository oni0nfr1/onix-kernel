//! TODO: UART FIFO 구현
//!
//! 현재는 기본 비활성화를 위한 최소 메서드만 존재함

pub(crate) struct Fcr(u8);

impl Fcr {
    pub(crate) const fn new() -> Self {
        Self(0b0000_0000)
    }
}

impl From<u8> for Fcr {
    fn from(value: u8) -> Self {
        Self(value)
    }
}

impl From<Fcr> for u8 {
    fn from(value: Fcr) -> Self {
        value.0
    }
}