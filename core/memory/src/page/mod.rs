pub mod alloc;

use crate::address::{PhysAddress, VirtAddress};

// TODO: rust-lang/rust#26925 이슈가 해결되었을 때 이 트레잇의 Copy + Ord + Eq 트레잇 바운드를 제거한다.
// https://github.com/rust-lang/rust/issues/26925
pub trait PageSize: Copy + Ord + Eq {
    const SIZE: usize;
}

pub trait PhysFrame: Copy + Ord + Eq {
    type Address: PhysAddress;
    type Size: PageSize;

    fn start_address(self) -> Self::Address;
}

pub trait PhysFrameRange: Copy + Eq + IntoIterator<Item = Self::Frame> {
    type Frame: PhysFrame;

    fn start(self) -> Self::Frame;
    fn len(self) -> usize;
}

pub trait VirtPage: Copy + Ord + Eq {
    type Address: VirtAddress;
    type Size: PageSize;

    /// 시작 주소가 `Self::Size::SIZE`에 정렬되어 있으면 페이지를 만든다.
    ///
    /// 정렬되지 않은 주소를 내림하지 않고 `None`을 반환한다.
    fn from_start_address(address: Self::Address) -> Option<Self>;

    fn start_address(self) -> Self::Address;
}

pub trait VirtPageRange: Copy + Eq + IntoIterator<Item = Self::Page> {
    type Page: VirtPage;

    /// `start`부터 `count`개의 페이지를 담는 범위를 만든다.
    ///
    /// `count`가 0이거나 범위가 아키텍처의 유효한 가상 주소 범위를 벗어나면 `None`을 반환한다.
    fn from_start_and_count(start: Self::Page, count: usize) -> Option<Self>;

    fn start(self) -> Self::Page;
    fn len(self) -> usize;
}
