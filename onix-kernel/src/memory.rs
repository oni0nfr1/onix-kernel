use limine_boot::memory::{self as limine_memory, Hhdm};
use kernel_memory::{
    address::PhysAddress,
    translation::{PhysToVirt, VirtToPhys},
};
use x86_64::memory::{
    address::{PhysAddr, PhysAddrLimit, VirtAddr},
    page::{PhysFrameRange, Size4KiB, alloc::FrameAlloc},
};

/// Limine HHDM의 고정 오프셋으로 물리 주소와 가상 주소를 변환한다.
pub(super) struct HhdmTranslation<'hhdm> {
    hhdm: &'hhdm Hhdm,
    /// 가상 주소에서 얻은 물리 주소를 검증하는 데 쓴다.
    phys_limit: PhysAddrLimit,
}

impl<'hhdm> HhdmTranslation<'hhdm> {
    pub(super) fn new(hhdm: &'hhdm Hhdm, phys_limit: PhysAddrLimit) -> Self {
        Self { hhdm, phys_limit }
    }
}

impl PhysToVirt for HhdmTranslation<'_> {
    type Phys = PhysAddr;
    type Virt = VirtAddr;

    fn to_virt(&self, address: PhysAddr) -> Option<VirtAddr> {
        VirtAddr::new(self.hhdm.phys_to_virt(address.as_raw())?)
    }
}

impl VirtToPhys for HhdmTranslation<'_> {
    type Phys = PhysAddr;
    type Virt = VirtAddr;

    fn to_phys(&self, address: VirtAddr) -> Option<PhysAddr> {
        self.phys_limit.addr(self.hhdm.virt_to_phys(address.as_u64())?)
    }
}

pub(super) fn init_frame_allocator<'map, 'hhdm>(
    translation: &'map HhdmTranslation<'hhdm>,
    phys_limit: PhysAddrLimit,
) -> FrameAlloc<'map, HhdmTranslation<'hhdm>> {
    assert_eq!(
        limine_memory::uses_minimum_paging_mode(),
        Some(true),
        "Limine should report four-level paging on x86_64"
    );
    let spaces = limine_memory::usable_ranges()
        .expect("Limine should provide a memory map")
        .map(|(base, byte_len)| {
            PhysFrameRange::<Size4KiB>::from_start_and_len(base, byte_len, phys_limit).unwrap_or_else(|| {
                panic!("invalid Limine usable memory range (base {base:#x}, length {byte_len:#x})")
            })
        });

    // SAFETY: Limine의 USABLE 항목은 부트로더, 커널, 장치가 점유한 영역과 겹치지 않는
    // RAM이며 활성 HHDM에 연속적으로 쓰기 가능하게 매핑된다. translation은 그 HHDM의
    // 고정 오프셋으로 주소를 변환한다. kmain은 해당 RAM을 이 할당기에만 넘기고,
    // 할당기를 사용하는 동안 부트로더가 설정한 페이지 테이블을 유지한다.
    unsafe { FrameAlloc::new(spaces, translation) }.expect("frame allocator initialization failed")
}
