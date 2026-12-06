use kernel_direct_map::DirectMapPages;
use kernel_slab::kmalloc::Kmalloc;
use limine_boot::memory::{self as limine_memory, Hhdm};
use kernel_memory::{
    address::PhysAddress,
    page::{PageSize, PhysFrameRange as _, VirtPageRange as _},
    translation::{FrameToPage, PageToFrame, PhysToVirt, VirtToPhys},
};
use crate::heap::LocalHeap;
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

/// 커널의 직접 매핑(HHDM) 페이지 공급원
pub(super) type KernelPages<'map, 'hhdm> =
    DirectMapPages<FrameAlloc<'map, HhdmTranslation<'hhdm>>, HhdmTranslation<'hhdm>>;

/// kmain 안에서 쓰는 지역 커널 힙
pub(super) type KernelLocalHeap<'map, 'hhdm> = LocalHeap<Size4KiB, KernelPages<'map, 'hhdm>>;

/// 프레임 할당기를 넘겨받아 HHDM 위에 지역 커널 힙을 만든다.
///
/// 프레임 할당기는 HHDM 변환기를 따로 빌리고 있으므로, 힙의 페이지 공급원에는 같은 HHDM으로 만든
/// 새 변환기를 넘긴다.
pub(super) fn init_local_heap<'map, 'hhdm>(
    frame_allocator: FrameAlloc<'map, HhdmTranslation<'hhdm>>,
    hhdm: &'hhdm Hhdm,
    phys_limit: PhysAddrLimit,
) -> KernelLocalHeap<'map, 'hhdm> {
    let translation = HhdmTranslation::new(hhdm, phys_limit);

    // SAFETY:
    // - frame_allocator는 Limine USABLE 영역만 관리하며(init_frame_allocator 참고), 돌려주는 프레임은 다른 곳이
    //   쓰지 않는 RAM이다. 이 함수가 할당기를 넘겨받으므로 이후 할당은 모두 이 공급원을 거친다.
    // - Limine의 HHDM은 USABLE 영역 전체를 오프셋만큼 떨어진 상위 절반 주소에 읽기·쓰기 가능하게 연속으로 매핑한다.
    //   물리 페이지를 같은 오프셋의 가상 페이지로 매핑하려면 오프셋이 4KiB에 정렬되어야 하므로, 4KiB 프레임과
    //   그 범위의 변환은 항상 정렬된 canonical 페이지가 된다.
    // - kmain은 이 힙을 쓰는 동안 부트로더가 설정한 페이지 테이블을 바꾸지 않는다.
    // - HhdmTranslation의 두 변환은 같은 고정 오프셋을 더하고 빼므로 서로의 역변환이다.
    let pages = unsafe { DirectMapPages::new(frame_allocator, translation) };
    let kmalloc = Kmalloc::new(pages).expect("4KiB pages should hold every kmalloc size class");
    LocalHeap::new(kmalloc)
}
