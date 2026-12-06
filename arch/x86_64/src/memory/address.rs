use kernel_memory::address::{PhysAddress, VirtAddress};

/// 현재 CPU가 지원하는 범위 안의 물리 주소입니다.
///
/// 정수에서 새로 만들 때는 [`PhysAddrLimit::addr`]로 범위를 검사한다.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct PhysAddr(u64);

impl PhysAddr {
    pub(super) fn address_at_or_below(self, address: u64) -> Option<Self> {
        (address <= self.0).then_some(Self(address))
    }
}

impl PhysAddress for PhysAddr {
    type Raw = u64;

    fn as_raw(self) -> Self::Raw {
        self.0
    }
}

/// 현재 CPU가 지원하는 물리 주소 폭(MAXPHYADDR)이다.
///
/// [`CpuInfo::phys_addr_limit`](crate::cpu::CpuInfo::phys_addr_limit)으로 얻으며,
/// 정수에서 [`PhysAddr`]을 만들 때 범위 검사의 근거가 된다.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PhysAddrLimit {
    /// 불변식: 1 이상 [`PhysAddrLimit::MAX_BITS`] 이하
    bits: u8,
}

impl PhysAddrLimit {
    /// x86_64 아키텍처의 최대 물리 주소 폭
    pub const MAX_BITS: u8 = 52;

    /// 물리 주소 폭이 1 이상 [`Self::MAX_BITS`] 이하이면 값을 만든다.
    pub(crate) fn from_bits(bits: u8) -> Option<Self> {
        (1..=Self::MAX_BITS)
            .contains(&bits)
            .then_some(Self { bits })
    }

    pub fn bits(self) -> u8 {
        self.bits
    }

    /// `address`가 이 폭으로 표현되는 범위 안에 있으면 물리 주소로 만든다.
    pub fn addr(self, address: u64) -> Option<PhysAddr> {
        // bits는 52 이하이므로 시프트 양이 u64의 비트 수보다 작다.
        (address >> self.bits == 0).then_some(PhysAddr(address))
    }
}

/// x86_64 4단계 페이징에서 canonical인 가상 주소입니다.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct VirtAddr(u64);

impl VirtAddr {
    pub(super) const SIGN_BIT: u32 = 47;

    pub fn new(address: u64) -> Option<Self> {
        let prefix = address >> Self::SIGN_BIT;
        (prefix == 0 || prefix == u64::MAX >> Self::SIGN_BIT).then_some(Self(address))
    }

    pub fn as_u64(self) -> u64 {
        self.0
    }
}

impl VirtAddress for VirtAddr {}

impl From<VirtAddr> for usize {
    fn from(value: VirtAddr) -> Self {
        value.0 as Self
    }
}

/// `usize` 값이 x86_64 4단계 페이징의 canonical 주소가 아니다.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NonCanonicalAddr;

impl TryFrom<usize> for VirtAddr {
    type Error = NonCanonicalAddr;

    fn try_from(value: usize) -> Result<Self, Self::Error> {
        let address = u64::try_from(value).map_err(|_| NonCanonicalAddr)?;
        Self::new(address).ok_or(NonCanonicalAddr)
    }
}
