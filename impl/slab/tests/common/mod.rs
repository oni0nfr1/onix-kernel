//! 호스트 힙에서 페이지 크기에 정렬된 메모리를 받아 공급하는 가짜 페이지 할당기.
//!
//! 페이지 트레잇은 주소 값만 넘기므로, 이 할당기는 블록의 출처를 노출하고 SLAB은
//! `with_exposed_provenance_mut`로 포인터를 다시 만든다. 커널의 직접 매핑 영역도 같은 방식이다.
//! 따라서 Miri는 다음처럼 노출된 출처를 허용하고 실행한다.
//!
//! ```text
//! MIRIFLAGS=-Zmiri-permissive-provenance cargo miri test -p slab -p direct-map
//! ```

#![allow(dead_code)]

use std::{
    alloc::{self, Layout},
    collections::HashMap,
};

use kernel_memory::{
    address::VirtAddress,
    page::{
        PageSize, VirtPage, VirtPageRange,
        alloc::{PageAllocator, PageRangeAllocator, PageRangeReclaimer, PageReclaimer},
    },
};

pub const PAGE_SIZE: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Size4K;
impl PageSize for Size4K {
    const SIZE: usize = PAGE_SIZE;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Virt(pub usize);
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
pub struct Page(pub usize);
impl VirtPage for Page {
    type Address = Virt;
    type Size = Size4K;
    fn from_start_address(address: Virt) -> Option<Self> {
        address.0.is_multiple_of(PAGE_SIZE).then_some(Self(address.0))
    }
    fn start_address(self) -> Virt {
        Virt(self.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageRange {
    pub start: Page,
    pub len: usize,
}
impl IntoIterator for PageRange {
    type Item = Page;
    type IntoIter = std::vec::IntoIter<Page>;
    fn into_iter(self) -> Self::IntoIter {
        (0..self.len)
            .map(|i| Page(self.start.0 + i * PAGE_SIZE))
            .collect::<Vec<_>>()
            .into_iter()
    }
}
impl VirtPageRange for PageRange {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FakePageError {
    /// 허용한 페이지 수를 넘었다.
    OutOfPages,
    /// 현재 할당과 정확히 일치하지 않는 페이지나 범위를 반환했다.
    NotAllocated,
}

struct Block {
    /// 호스트 할당자에서 받은 실제 시작 포인터
    base: *mut u8,
    layout: Layout,
    pages: usize,
}

/// 호스트 힙에서 정렬된 블록을 받아 페이지로 공급한다.
///
/// `misalign`이 켜져 있으면 블록 시작에서 8바이트 어긋난 주소를 페이지로 돌려준다.
pub struct FakePages {
    limit: usize,
    used: usize,
    pub misalign: bool,
    /// 공급한 페이지 시작 주소 → 블록
    blocks: HashMap<usize, Block>,
}

impl FakePages {
    pub fn new(limit: usize) -> Self {
        Self { limit, used: 0, misalign: false, blocks: HashMap::new() }
    }

    /// 아직 반환되지 않은 페이지 수
    pub fn used_pages(&self) -> usize {
        self.used
    }

    fn allocate_pages(&mut self, count: usize) -> Result<usize, FakePageError> {
        if count == 0 || self.used + count > self.limit {
            return Err(FakePageError::OutOfPages);
        }
        // 어긋난 주소를 내줄 때도 블록 안에 머물도록 한 페이지를 더 받는다.
        let layout = Layout::from_size_align((count + 1) * PAGE_SIZE, PAGE_SIZE).unwrap();
        // SAFETY: 크기가 0이 아니다.
        let base = unsafe { alloc::alloc(layout) };
        assert!(!base.is_null(), "host allocation failed");
        let start = base.expose_provenance() + if self.misalign { 8 } else { 0 };
        self.blocks.insert(start, Block { base, layout, pages: count });
        self.used += count;
        Ok(start)
    }

    fn deallocate_pages(&mut self, start: usize, count: usize) -> Result<(), FakePageError> {
        match self.blocks.get(&start) {
            Some(block) if block.pages == count => {}
            _ => return Err(FakePageError::NotAllocated),
        }
        let block = self.blocks.remove(&start).unwrap();
        // SAFETY: `allocate_pages`에서 같은 레이아웃으로 받은 블록이다.
        unsafe { alloc::dealloc(block.base, block.layout) };
        self.used -= count;
        Ok(())
    }
}

impl Drop for FakePages {
    fn drop(&mut self) {
        for (_, block) in self.blocks.drain() {
            // SAFETY: `allocate_pages`에서 같은 레이아웃으로 받은 블록이다.
            unsafe { alloc::dealloc(block.base, block.layout) };
        }
    }
}

// SAFETY: 공급하는 메모리는 이 할당기만 받은 호스트 힙 블록으로, 반환되기 전까지 다른 할당에 쓰이지 않고
// 이 할당기도 접근하지 않는다. 출처를 노출했으므로 받는 쪽이 주소에서 포인터를 다시 만들 수 있다.
// (`misalign` 모드에서도 공급한 범위는 한 페이지 더 받은 블록 안에 있다.)
unsafe impl PageAllocator<Size4K> for FakePages {
    type Page = Page;
    type Error = FakePageError;
    fn allocate(&mut self) -> Result<Page, FakePageError> {
        self.allocate_pages(1).map(Page)
    }
}

impl PageReclaimer<Size4K> for FakePages {
    unsafe fn deallocate(&mut self, page: Page) -> Result<(), FakePageError> {
        self.deallocate_pages(page.0, 1)
    }
}

// SAFETY: `PageAllocator` 구현과 같다.
unsafe impl PageRangeAllocator<Size4K> for FakePages {
    type PageRange = PageRange;
    fn allocate_range(&mut self, count: usize) -> Result<PageRange, FakePageError> {
        self.allocate_pages(count).map(|start| PageRange { start: Page(start), len: count })
    }
}

impl PageRangeReclaimer<Size4K> for FakePages {
    unsafe fn deallocate_range(&mut self, range: PageRange) -> Result<(), FakePageError> {
        self.deallocate_pages(range.start.0, range.len)
    }
}
