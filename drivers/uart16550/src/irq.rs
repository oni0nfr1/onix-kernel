//! TODO: UART 인터럽트 구현과 그에 따른 동기화 기능 준비
//!
//! 현재는 기본 비활성화를 위한 최소 메서드만 존재함

pub(crate) struct Ier(u8);

impl Ier {
    pub(crate) const fn new() -> Self {
        Self(0b0000_0000)
    }
}

impl From<u8> for Ier {
    fn from(value: u8) -> Self {
        Self(value)
    }
}

impl From<Ier> for u8 {
    fn from(value: Ier) -> Self {
        value.0
    }
}