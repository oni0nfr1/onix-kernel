//! x86_64 가상 페이지와 가상 페이지 범위.

use core::marker::PhantomData;

use kernel_memory::page::PageSize;

use crate::memory::address::VirtAddr;

/// x86-64의 가상 페이지를 나타내는 타입이다.
///
/// 시작 주소가 `S::SIZE`에 정렬된 canonical 주소다. 해당 페이지의 매핑 상태나
/// 주소 영역의 용도를 보장하지 않는다.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct VirtPage<S: PageSize> {
    base: VirtAddr,
    size: PhantomData<S>,
}

impl<S> VirtPage<S>
where
    S: PageSize,
{
    /// 시작 주소가 `S::SIZE`에 정렬되어 있으면 페이지를 반환한다.
    pub fn from_start_address(address: VirtAddr) -> Option<Self> {
        address
            .as_u64()
            .is_multiple_of(S::SIZE as u64)
            .then_some(Self {
                base: address,
                size: PhantomData,
            })
    }

    pub fn start_address(self) -> VirtAddr {
        self.base
    }
}

impl<S> kernel_memory::page::VirtPage for VirtPage<S>
where
    S: PageSize,
{
    type Address = VirtAddr;
    type Size = S;

    fn from_start_address(address: Self::Address) -> Option<Self> {
        // 같은 이름의 고유 메서드가 트레잇 메서드보다 우선하므로 재귀하지 않는다.
        VirtPage::from_start_address(address)
    }

    fn start_address(self) -> Self::Address {
        self.base
    }
}

/// 시작 페이지부터 마지막 주소까지의 연속 가상 페이지 범위다.
///
/// 범위 전체가 canonical 주소 공간의 한쪽 절반 안에 있다. 상위 절반의 마지막 페이지를
/// 포함하면 끝 주소(미포함)가 2^64가 되므로, [`PhysFrameRange`](super::PhysFrameRange)와 달리
/// 끝을 마지막 주소(포함)로만 노출한다.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VirtPageRange<S: PageSize> {
    start: VirtPage<S>,
    /// 불변식: `start`와 같은 canonical 절반에 있고, 범위의 바이트 길이는 `S::SIZE`의 배수다.
    last_address: VirtAddr,
}

impl<S> VirtPageRange<S>
where
    S: PageSize,
{
    /// 시작 주소와 바이트 길이로 범위를 만든다.
    ///
    /// 길이가 0이거나 페이지 크기의 배수가 아니거나, 시작 주소가 정렬되어 있지 않거나,
    /// 범위가 canonical이 아닌 주소를 포함하면 `None`을 반환한다.
    pub fn from_start_and_len(start: u64, byte_len: u64) -> Option<Self> {
        if byte_len == 0 || !byte_len.is_multiple_of(S::SIZE as u64) {
            return None;
        }

        let last_address = VirtAddr::new(start.checked_add(byte_len - 1)?)?;
        let start_address = VirtAddr::new(start)?;
        if !Self::in_same_half(start_address, last_address) {
            return None;
        }

        Some(Self {
            start: VirtPage::from_start_address(start_address)?,
            last_address,
        })
    }

    /// 시작 페이지부터 `count`개의 페이지를 담는 범위를 만든다.
    ///
    /// `count`가 0이거나 범위가 canonical이 아닌 주소를 포함하면 `None`을 반환한다.
    pub fn from_start_and_count(start: VirtPage<S>, count: usize) -> Option<Self> {
        let byte_len = u64::try_from(count)
            .ok()?
            .checked_mul(S::SIZE as u64)?;
        Self::from_start_and_len(start.base.as_u64(), byte_len)
    }

    pub fn start(self) -> VirtPage<S> {
        self.start
    }

    /// 범위에 포함되는 마지막 주소
    pub fn last_address(self) -> VirtAddr {
        self.last_address
    }

    /// `start`부터 페이지 크기 `T`의 페이지 `count`개가 이 범위 안에 온전히 들어가면
    /// 그 구간을 범위로 반환한다.
    ///
    /// `count`가 0이거나 구간이 이 범위를 벗어나면 `None`을 반환한다.
    pub fn subrange<T: PageSize>(
        self,
        start: VirtPage<T>,
        count: usize,
    ) -> Option<VirtPageRange<T>> {
        let first = start.base.as_u64();
        if count == 0 || first < self.start.base.as_u64() {
            return None;
        }

        let byte_len = u64::try_from(count).ok()?.checked_mul(T::SIZE as u64)?;
        // count가 1 이상이고 T::SIZE가 0이 아니므로 byte_len은 1 이상이다.
        let last = first.checked_add(byte_len - 1)?;
        if last > self.last_address.as_u64() {
            return None;
        }

        // last는 이 범위 안의 주소이므로 start와 같은 절반에 있는 canonical 주소다.
        Some(VirtPageRange {
            start,
            last_address: VirtAddr::new(last)?,
        })
    }

    pub(super) fn page_count(self) -> usize {
        let span = self.last_address.as_u64() - self.start.base.as_u64();
        // 범위는 canonical 절반(2^47바이트) 안에 있으므로 개수는 usize에 들어간다.
        (span / S::SIZE as u64) as usize + 1
    }

    pub(super) fn page_at(self, index: usize) -> Option<VirtPage<S>> {
        let offset = u64::try_from(index).ok()?.checked_mul(S::SIZE as u64)?;
        let address = self.start.base.as_u64().checked_add(offset)?;
        if address > self.last_address.as_u64() {
            return None;
        }

        VirtPage::from_start_address(VirtAddr::new(address)?)
    }

    /// `address`를 포함하는 페이지의 범위 안 인덱스를 구한다. 범위 밖이면 `None`을 반환한다.
    #[allow(dead_code, reason = "PhysFrameRange::index_of와 대칭으로 두며, 아직 사용처가 없다")]
    pub(super) fn index_of(self, address: VirtAddr) -> Option<usize> {
        if address < self.start.base || address > self.last_address {
            return None;
        }

        let offset = address.as_u64() - self.start.base.as_u64();
        usize::try_from(offset / S::SIZE as u64).ok()
    }

    /// 두 canonical 주소가 같은 절반에 있는지 확인한다.
    fn in_same_half(first: VirtAddr, second: VirtAddr) -> bool {
        first.as_u64() >> VirtAddr::SIGN_BIT == second.as_u64() >> VirtAddr::SIGN_BIT
    }
}

impl<S> kernel_memory::page::VirtPageRange for VirtPageRange<S>
where
    S: PageSize,
{
    type Page = VirtPage<S>;

    fn from_start_and_count(start: Self::Page, count: usize) -> Option<Self> {
        // 같은 이름의 고유 메서드가 트레잇 메서드보다 우선하므로 재귀하지 않는다.
        VirtPageRange::from_start_and_count(start, count)
    }

    fn start(self) -> Self::Page {
        self.start
    }

    fn len(self) -> usize {
        self.page_count()
    }
}

impl<S> IntoIterator for VirtPageRange<S>
where
    S: PageSize,
{
    type Item = VirtPage<S>;
    type IntoIter = VirtPageIter<S>;

    fn into_iter(self) -> Self::IntoIter {
        VirtPageIter {
            range: self,
            next: 0,
        }
    }
}

/// [`VirtPageRange`]의 페이지를 시작 주소 순서로 순회한다.
#[derive(Clone, Debug)]
pub struct VirtPageIter<S: PageSize> {
    range: VirtPageRange<S>,
    /// 다음에 반환할 페이지의 범위 안 인덱스
    next: usize,
}

impl<S> Iterator for VirtPageIter<S>
where
    S: PageSize,
{
    type Item = VirtPage<S>;

    fn next(&mut self) -> Option<Self::Item> {
        let page = self.range.page_at(self.next)?;
        self.next += 1;
        Some(page)
    }
}
