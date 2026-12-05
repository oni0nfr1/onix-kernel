pub mod alloc;
pub mod mapping;

mod frame;
mod virt;

pub use frame::{PhysFrame, PhysFrameIter, PhysFrameRange};
pub use virt::{VirtPage, VirtPageIter, VirtPageRange};

use kernel_memory::page::PageSize;

// TODO: rust-lang/rust#26925 이슈가 해결되었을 때 이 구조체의 derive를 제거한다.
// https://github.com/rust-lang/rust/issues/26925
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Size4KiB;

impl PageSize for Size4KiB {
    const SIZE: usize = 4 * 1024;
}

// TODO: rust-lang/rust#26925 이슈가 해결되었을 때 이 구조체의 derive를 제거한다.
// https://github.com/rust-lang/rust/issues/26925
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Size2MiB;

impl PageSize for Size2MiB {
    const SIZE: usize = 2 * 1024 * 1024;
}

// TODO: rust-lang/rust#26925 이슈가 해결되었을 때 이 구조체의 derive를 제거한다.
// https://github.com/rust-lang/rust/issues/26925
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Size1GiB;

impl PageSize for Size1GiB {
    const SIZE: usize = 1024 * 1024 * 1024;
}
