//! x86_64 가상 페이지와 가상 페이지 범위.

use crate::memory::address::VirtAddr;

/// 4KiB 가상 페이지의 시작 주소입니다.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct VirtPage(VirtAddr);

impl VirtPage {
    pub const SIZE: u64 = 4096;

    /// 시작 주소가 4KiB에 정렬되어 있으면 페이지를 반환합니다.
    pub fn from_start_address(address: VirtAddr) -> Option<Self> {
        todo!()
    }

    pub fn start_address(self) -> VirtAddr {
        todo!()
    }
}
