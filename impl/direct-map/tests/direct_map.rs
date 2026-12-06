//! 가짜 프레임 할당기와 고정 오프셋 변환기로 `DirectMapPages`를 검증한다.
//!
//! `DirectMapPages`는 공급한 페이지에 접근하지 않으므로 실제 메모리 없이 주소 계산만으로 검사한다.

use std::collections::BTreeSet;

use direct_map::{DirectMapError, DirectMapPages};
use kernel_memory::{
    address::{PhysAddress, VirtAddress},
    page::{
        self, PageSize,
        alloc::{
            FrameAllocator, FrameRangeAllocator, FrameRangeReclaimer, FrameReclaimer,
            PageAllocator, PageRangeAllocator, PageRangeReclaimer, PageReclaimer,
        },
    },
    translation::{FrameToPage, PageToFrame, PhysToVirt, VirtToPhys},
};

const SIZE: u64 = 4096;
const OFFSET: u64 = 0x1000_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Size4K;
impl PageSize for Size4K {
    const SIZE: usize = SIZE as usize;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Phys(u64);
impl PhysAddress for Phys {
    type Raw = u64;
    fn as_raw(self) -> u64 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Virt(usize);
impl VirtAddress for Virt {}
impl From<Virt> for usize {
    fn from(value: Virt) -> usize {
        value.0
    }
}
impl From<usize> for Virt {
    fn from(value: usize) -> Self {
        Self(value)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Frame(u64);
impl page::PhysFrame for Frame {
    type Address = Phys;
    type Size = Size4K;
    fn start_address(self) -> Phys {
        Phys(self.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FrameRange {
    start: Frame,
    len: usize,
}
impl IntoIterator for FrameRange {
    type Item = Frame;
    type IntoIter = std::vec::IntoIter<Frame>;
    fn into_iter(self) -> Self::IntoIter {
        (0..self.len as u64)
            .map(|i| Frame(self.start.0 + i * SIZE))
            .collect::<Vec<_>>()
            .into_iter()
    }
}
impl page::PhysFrameRange for FrameRange {
    type Frame = Frame;
    fn start(self) -> Frame {
        self.start
    }
    fn len(self) -> usize {
        self.len
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Page(usize);
impl page::VirtPage for Page {
    type Address = Virt;
    type Size = Size4K;
    fn from_start_address(address: Virt) -> Option<Self> {
        address.0.is_multiple_of(SIZE as usize).then_some(Self(address.0))
    }
    fn start_address(self) -> Virt {
        Virt(self.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PageRange {
    start: Page,
    len: usize,
}
impl IntoIterator for PageRange {
    type Item = Page;
    type IntoIter = std::vec::IntoIter<Page>;
    fn into_iter(self) -> Self::IntoIter {
        (0..self.len)
            .map(|i| Page(self.start.0 + i * SIZE as usize))
            .collect::<Vec<_>>()
            .into_iter()
    }
}
impl page::VirtPageRange for PageRange {
    type Page = Page;
    fn from_start_and_count(start: Page, count: usize) -> Option<Self> {
        (count != 0).then_some(Self { start, len: count })
    }
    fn start(self) -> Page {
        self.start
    }
    fn len(self) -> usize {
        self.len
    }
}

/// 물리 주소 `[0, frame_count * SIZE)`를 관리하는 가짜 프레임 할당기다.
struct FakeFrames {
    frame_count: u64,
    used: BTreeSet<u64>,
}

impl FakeFrames {
    fn new(frame_count: u64) -> Self {
        Self { frame_count, used: BTreeSet::new() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FakeFrameError {
    OutOfFrames,
    NotAllocated,
}

impl FrameAllocator<Size4K> for FakeFrames {
    type Frame = Frame;
    type Error = FakeFrameError;
    fn allocate(&mut self) -> Result<Frame, FakeFrameError> {
        self.allocate_range(1).map(|range| range.start)
    }
}

impl FrameReclaimer<Size4K> for FakeFrames {
    unsafe fn deallocate(&mut self, frame: Frame) -> Result<(), FakeFrameError> {
        unsafe { self.deallocate_range(FrameRange { start: frame, len: 1 }) }
    }
}

impl FrameRangeAllocator<Size4K> for FakeFrames {
    type FrameRange = FrameRange;
    fn allocate_range(&mut self, count: usize) -> Result<FrameRange, FakeFrameError> {
        let count = count as u64;
        let start = (0..self.frame_count.saturating_sub(count - 1))
            .find(|&first| (first..first + count).all(|i| !self.used.contains(&i)))
            .ok_or(FakeFrameError::OutOfFrames)?;
        self.used.extend(start..start + count);
        Ok(FrameRange { start: Frame(start * SIZE), len: count as usize })
    }
}

impl FrameRangeReclaimer<Size4K> for FakeFrames {
    unsafe fn deallocate_range(&mut self, range: FrameRange) -> Result<(), FakeFrameError> {
        let first = range.start.0 / SIZE;
        let indices = first..first + range.len as u64;
        if !indices.clone().all(|i| self.used.contains(&i)) {
            return Err(FakeFrameError::NotAllocated);
        }
        for i in indices {
            self.used.remove(&i);
        }
        Ok(())
    }
}

/// `virt = phys + OFFSET`로 변환한다. `limit` 이상인 물리 주소는 변환하지 않는다.
struct FakeTranslation {
    limit: u64,
}

impl PhysToVirt for FakeTranslation {
    type Phys = Phys;
    type Virt = Virt;
    fn to_virt(&self, address: Phys) -> Option<Virt> {
        (address.0 < self.limit).then(|| Virt((address.0 + OFFSET) as usize))
    }
}

impl VirtToPhys for FakeTranslation {
    type Phys = Phys;
    type Virt = Virt;
    fn to_phys(&self, address: Virt) -> Option<Phys> {
        let phys = (address.0 as u64).checked_sub(OFFSET)?;
        (phys < self.limit).then_some(Phys(phys))
    }
}

impl FrameToPage<Size4K> for FakeTranslation {
    type Frame = Frame;
    type Page = Page;
    type FrameRange = FrameRange;
    type PageRange = PageRange;
    fn to_page(&self, frame: Frame) -> Option<Page> {
        Some(Page(self.to_virt(Phys(frame.0))?.0))
    }
    fn to_page_range(&self, range: FrameRange) -> Option<PageRange> {
        let last = range.start.0 + (range.len as u64 - 1) * SIZE;
        self.to_virt(Phys(last))?;
        Some(PageRange { start: self.to_page(range.start)?, len: range.len })
    }
}

impl PageToFrame<Size4K> for FakeTranslation {
    type Frame = Frame;
    type Page = Page;
    type FrameRange = FrameRange;
    type PageRange = PageRange;
    fn to_frame(&self, page: Page) -> Option<Frame> {
        Some(Frame(self.to_phys(Virt(page.0))?.0))
    }
    fn to_frame_range(&self, range: PageRange) -> Option<FrameRange> {
        let last = range.start.0 + (range.len - 1) * SIZE as usize;
        self.to_phys(Virt(last))?;
        Some(FrameRange { start: self.to_frame(range.start)?, len: range.len })
    }
}

fn pages(frame_count: u64, limit: u64) -> DirectMapPages<FakeFrames, FakeTranslation> {
    // SAFETY: 테스트의 가짜 프레임과 페이지는 실제 메모리가 아니며, 이 테스트는 공급받은 페이지에 접근하지 않는다.
    unsafe { DirectMapPages::new(FakeFrames::new(frame_count), FakeTranslation { limit }) }
}

fn used_frames(pages: DirectMapPages<FakeFrames, FakeTranslation>) -> usize {
    pages.into_parts().0.used.len()
}

#[test]
fn allocate_translates_frame_and_deallocate_returns_it() {
    let mut pages = pages(4, u64::MAX);

    let page: Page = PageAllocator::<Size4K>::allocate(&mut pages).unwrap();
    assert_eq!(page, Page(OFFSET as usize));

    unsafe { PageReclaimer::<Size4K>::deallocate(&mut pages, page) }.unwrap();
    assert_eq!(used_frames(pages), 0);
}

#[test]
fn allocate_propagates_frame_error() {
    let mut pages = pages(1, u64::MAX);
    PageAllocator::<Size4K>::allocate(&mut pages).unwrap();
    assert_eq!(
        PageAllocator::<Size4K>::allocate(&mut pages),
        Err(DirectMapError::Frame(FakeFrameError::OutOfFrames))
    );
}

#[test]
fn failed_translation_returns_the_frame() {
    // 변환 가능한 물리 주소가 없으므로 계약을 위반한 구성이다.
    let mut pages = pages(2, 0);
    assert_eq!(
        PageAllocator::<Size4K>::allocate(&mut pages),
        Err(DirectMapError::Translation)
    );
    assert_eq!(
        PageRangeAllocator::<Size4K>::allocate_range(&mut pages, 2),
        Err(DirectMapError::Translation)
    );
    assert_eq!(used_frames(pages), 0);
}

#[test]
fn deallocate_rejects_page_outside_direct_map() {
    let mut pages = pages(2, u64::MAX);
    let below_offset = Page(0);
    assert_eq!(
        unsafe { PageReclaimer::<Size4K>::deallocate(&mut pages, below_offset) },
        Err(DirectMapError::Translation)
    );
}

#[test]
fn deallocate_propagates_frame_error() {
    let mut pages = pages(2, u64::MAX);
    let never_allocated = Page(OFFSET as usize);
    assert_eq!(
        unsafe { PageReclaimer::<Size4K>::deallocate(&mut pages, never_allocated) },
        Err(DirectMapError::Frame(FakeFrameError::NotAllocated))
    );
}

#[test]
fn range_round_trip() {
    let mut pages = pages(8, u64::MAX);
    let single = PageAllocator::<Size4K>::allocate(&mut pages).unwrap();

    let range = PageRangeAllocator::<Size4K>::allocate_range(&mut pages, 3).unwrap();
    assert_eq!(range.start, Page((OFFSET + SIZE) as usize));
    assert_eq!(range.len, 3);

    unsafe { PageRangeReclaimer::<Size4K>::deallocate_range(&mut pages, range) }.unwrap();
    unsafe { PageReclaimer::<Size4K>::deallocate(&mut pages, single) }.unwrap();
    assert_eq!(used_frames(pages), 0);
}
