use core::arch::x86_64::__cpuid;

use kernel_memory::address::{PhysAddress, VirtAddress};

/// 현재 CPU가 지원하는 범위 안의 물리 주소입니다.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct PhysAddr(u64);

impl PhysAddr {
    pub fn new(address: u64) -> Option<Self> {
        const EXTENDED_LEAVES: u32 = 0x8000_0000;
        const ADDRESS_SIZE: u32 = 0x8000_0008;

        if __cpuid(EXTENDED_LEAVES).eax < ADDRESS_SIZE {
            return None;
        }

        let physical_bits = __cpuid(ADDRESS_SIZE).eax & 0xff;
        let limit = 1u64.checked_shl(physical_bits)?;
        (address < limit).then_some(Self(address))
    }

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
