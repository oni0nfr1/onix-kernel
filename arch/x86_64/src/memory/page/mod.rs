pub mod mapping;
pub mod alloc;

use core::marker::PhantomData;

use kernel_memory::{address::PhysAddress, page::PageSize};
use crate::memory::address::{PhysAddr, PhysAddrLimit, VirtAddr};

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

/// x86-64의 물리 프레임을 나타내는 타입이다.
///
/// 해당 프레임에 대한 소유권이나 매핑 상태를 보장하지 않는다.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct PhysFrame<S: PageSize> {
    base: PhysAddr,
    limit: PhantomData<S>,
}

impl<S> PhysFrame<S>
where
    S: PageSize,
{
    pub fn from_start_address(address: PhysAddr) -> Option<Self> {
        address
            .as_raw()
            .is_multiple_of(S::SIZE as u64)
            .then_some(Self {
                base: address,
                limit: PhantomData,
            })
    }

    pub fn start_address(self) -> PhysAddr {
        self.base
    }
}

impl<S> kernel_memory::page::PhysFrame for PhysFrame<S>
where
    S: PageSize,
{
    type Address = PhysAddr;
    type Size = S;

    fn start_address(self) -> Self::Address {
        self.base
    }
}

/// 시작 프레임을 포함하고 끝 주소를 제외하는 연속 물리 프레임 범위입니다.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PhysFrameRange<S: PageSize> {
    start: PhysFrame<S>,
    last_address: PhysAddr,
}

impl<S> PhysFrameRange<S>
where
    S: PageSize,
{
    /// 시작 주소와 바이트 길이로 범위를 만든다.
    ///
    /// 길이가 0이거나 프레임 크기의 배수가 아니거나, 시작 주소가 정렬되어 있지 않거나,
    /// 범위의 끝이 `limit`을 넘으면 `None`을 반환한다.
    pub fn from_start_and_len(start: u64, byte_len: u64, limit: PhysAddrLimit) -> Option<Self> {
        if byte_len == 0 || !byte_len.is_multiple_of(S::SIZE as u64) {
            return None;
        }

        let end_exclusive = start.checked_add(byte_len)?;
        let last_address = limit.addr(end_exclusive - 1)?;
        let start = PhysFrame::from_start_address(last_address.address_at_or_below(start)?)?;
        Some(Self {
            start,
            last_address,
        })
    }

    pub fn start(self) -> PhysFrame<S> {
        self.start
    }

    pub fn end_exclusive(self) -> u64 {
        self.last_address.as_raw() + 1
    }

    pub(super) fn frame_count(self) -> usize {
        (self.end_exclusive() - self.start.base.as_raw()) as usize / S::SIZE
    }

    pub(super) fn frame_at(self, index: usize) -> Option<PhysFrame<S>> {
        let offset = (index).checked_mul(S::SIZE)? as u64;
        PhysFrame::from_start_address(self.address_at(offset)?)
    }

    pub(super) fn address_at(self, byte_offset: u64) -> Option<PhysAddr> {
        let address = self.start.base.as_raw().checked_add(byte_offset)?;
        self.last_address.address_at_or_below(address)
    }

    /// 시작 프레임부터 `count`개의 프레임을 담는 범위를 만든다.
    ///
    /// `count`가 0이거나 범위의 끝이 `limit`을 넘으면 `None`을 반환한다.
    pub fn from_start_and_count(
        start: PhysFrame<S>,
        count: usize,
        limit: PhysAddrLimit,
    ) -> Option<Self> {
        let byte_len = u64::try_from(count)
            .ok()?
            .checked_mul(S::SIZE as u64)?;
        Self::from_start_and_len(start.base.as_raw(), byte_len, limit)
    }

    /// `start`부터 페이지 크기 `T`의 프레임 `count`개가 이 범위 안에 온전히 들어가면
    /// 그 구간을 범위로 반환한다.
    ///
    /// 새 범위의 끝은 이 범위의 끝에서 파생하므로 물리 주소 폭을 다시 검사하지 않는다.
    /// `count`가 0이거나 구간이 이 범위를 벗어나면 `None`을 반환한다.
    pub fn subrange<T: PageSize>(
        self,
        start: PhysFrame<T>,
        count: usize,
    ) -> Option<PhysFrameRange<T>> {
        let first = start.base.as_raw();
        if count == 0 || first < self.start.base.as_raw() {
            return None;
        }

        let byte_len = u64::try_from(count).ok()?.checked_mul(T::SIZE as u64)?;
        // count가 1 이상이고 T::SIZE가 0이 아니므로 byte_len은 1 이상이다.
        let last = first.checked_add(byte_len - 1)?;
        let last_address = self.last_address.address_at_or_below(last)?;
        Some(PhysFrameRange {
            start,
            last_address,
        })
    }

    /// `address`를 포함하는 프레임의 범위 안 인덱스를 구한다. 범위 밖이면 `None`을 반환한다.
    pub(super) fn index_of(self, address: PhysAddr) -> Option<usize> {
        if address > self.last_address {
            return None;
        }

        let offset = address.as_raw().checked_sub(self.start.base.as_raw())?;
        usize::try_from(offset / S::SIZE as u64).ok()
    }
}

impl<S> kernel_memory::page::PhysFrameRange for PhysFrameRange<S>
where
    S: PageSize,
{
    type Frame = PhysFrame<S>;

    fn start(self) -> Self::Frame {
        self.start
    }

    fn len(self) -> usize {
        self.frame_count()
    }
}

impl<S> IntoIterator for PhysFrameRange<S>
where
    S: PageSize,
{
    type Item = PhysFrame<S>;
    type IntoIter = PhysFrameIter<S>;

    fn into_iter(self) -> Self::IntoIter {
        PhysFrameIter {
            range: self,
            next: 0,
        }
    }
}

/// [`PhysFrameRange`]의 프레임을 시작 주소 순서로 순회한다.
#[derive(Clone, Debug)]
pub struct PhysFrameIter<S: PageSize> {
    range: PhysFrameRange<S>,
    /// 다음에 반환할 프레임의 범위 안 인덱스
    next: usize,
}

impl<S> Iterator for PhysFrameIter<S>
where
    S: PageSize,
{
    type Item = PhysFrame<S>;

    fn next(&mut self) -> Option<Self::Item> {
        let frame = self.range.frame_at(self.next)?;
        self.next += 1;
        Some(frame)
    }
}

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
