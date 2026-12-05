use limine_boot::memory::{self as limine_memory, Hhdm};
use kernel_memory::{
    address::PhysAddress,
    page::{PageSize, PhysFrameRange as _, VirtPageRange as _},
    translation::{FrameToPage, PageToFrame, PhysToVirt, VirtToPhys},
};
use x86_64::memory::{
    address::{PhysAddr, PhysAddrLimit, VirtAddr},
    page::{PhysFrame, PhysFrameRange, Size4KiB, VirtPage, VirtPageRange, alloc::FrameAlloc},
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

/// HHDM 오프셋이 `S::SIZE`에 정렬되어 있지 않으면 변환 결과가 페이지 경계에 맞지 않으므로
/// `None`을 반환한다.
impl<S: PageSize> FrameToPage<S> for HhdmTranslation<'_> {
    type Frame = PhysFrame<S>;
    type Page = VirtPage<S>;
    type FrameRange = PhysFrameRange<S>;
    type PageRange = VirtPageRange<S>;

    fn to_page(&self, frame: Self::Frame) -> Option<Self::Page> {
        VirtPage::from_start_address(self.to_virt(frame.start_address())?)
    }

    fn to_page_range(&self, frame_range: Self::FrameRange) -> Option<Self::PageRange> {
        let start = self.to_virt(frame_range.start().start_address())?;
        let byte_len = u64::try_from(frame_range.len())
            .ok()?
            .checked_mul(S::SIZE as u64)?;
        // HHDM 오프셋은 일정하므로 연속된 프레임은 연속된 가상 주소로 변환된다.
        VirtPageRange::from_start_and_len(start.as_u64(), byte_len)
    }
}

/// HHDM 오프셋이 `S::SIZE`에 정렬되어 있지 않거나 결과가 물리 주소 폭을 넘으면 `None`을 반환한다.
impl<S: PageSize> PageToFrame<S> for HhdmTranslation<'_> {
    type Frame = PhysFrame<S>;
    type Page = VirtPage<S>;
    type FrameRange = PhysFrameRange<S>;
    type PageRange = VirtPageRange<S>;

    fn to_frame(&self, page: Self::Page) -> Option<Self::Frame> {
        PhysFrame::from_start_address(self.to_phys(page.start_address())?)
    }

    fn to_frame_range(&self, page_range: Self::PageRange) -> Option<Self::FrameRange> {
        let start = <Self as PageToFrame<S>>::to_frame(self, page_range.start())?;
        PhysFrameRange::from_start_and_count(start, page_range.len(), self.phys_limit)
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
