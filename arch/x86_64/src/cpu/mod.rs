//! 실행 중인 CPU가 지원하는 기능과 하드웨어 매개변수.

use core::arch::x86_64::__cpuid;

use crate::memory::address::PhysAddrLimit;

/// 지원하는 최대 확장 leaf 번호를 EAX로 알려 주는 leaf
const EXTENDED_LEAVES: u32 = 0x8000_0000;
/// 물리·선형 주소 폭을 EAX로 알려 주는 leaf
const ADDRESS_SIZE: u32 = 0x8000_0008;
/// `ADDRESS_SIZE` leaf가 없을 때 Intel SDM이 정한 물리 주소 폭
const FALLBACK_PHYS_ADDR_BITS: u8 = 36;

/// 부트 CPU에서 수집한, 시스템 전체에서 공통으로 사용하는 CPU 정보다.
///
/// 모든 CPU가 같은 값을 가진다고 가정한다. AP를 초기화할 때 이 가정을 확인하는 절차는
/// 아직 없다.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CpuInfo {
    /// 물리 주소 폭 (MAXPHYADDR)
    phys_addr_limit: PhysAddrLimit,
}

impl CpuInfo {
    /// 현재 CPU에서 `cpuid`로 정보를 수집한다.
    ///
    /// 물리 주소 폭은 `CPUID.80000008h:EAX[7:0]`에서 얻는다. 이 leaf를 지원하지 않으면
    /// Intel SDM에 따라 36비트로 본다. CPU가 아키텍처 범위(1..=52)를 벗어난 값을
    /// 보고하면 `None`을 반환한다.
    pub fn detect() -> Option<Self> {
        let phys_addr_bits = if __cpuid(EXTENDED_LEAVES).eax >= ADDRESS_SIZE {
            // EAX[7:0]만 남기므로 u8로 잘리지 않는다.
            (__cpuid(ADDRESS_SIZE).eax & 0xff) as u8
        } else {
            FALLBACK_PHYS_ADDR_BITS
        };

        Some(Self {
            phys_addr_limit: PhysAddrLimit::from_bits(phys_addr_bits)?,
        })
    }

    /// 물리 주소를 검증하는 데 쓰는 맥락을 반환한다.
    pub fn phys_addr_limit(&self) -> PhysAddrLimit {
        self.phys_addr_limit
    }
}
