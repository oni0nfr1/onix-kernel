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

    fn start_address(self) -> Self::Address;
}

pub trait VirtPageRange: Copy + Eq + IntoIterator<Item = Self::Page> {
    type Page: VirtPage;

    fn start(self) -> Self::Page;
    fn len(self) -> usize;
}
