//! 크기 클래스별 SLAB 캐시와 연속 페이지 할당을 조합한 바이트 할당기.

use core::{alloc::Layout, marker::PhantomData, ptr::NonNull};

use kernel_memory::page::{
    PageSize, VirtPage, VirtPageRange,
    alloc::{PageAllocator, PageRangeAllocator, PageRangeReclaimer, PageReclaimer},
};

use crate::cache::{SlabAllocError, SlabCache, SlabCacheInitError};

/// 크기와 정렬이 같은 크기 클래스 배치를 만든다. 상수 평가 중에만 쓰므로 실패는 컴파일 오류가 된다.
const fn class(size: usize) -> Layout {
    match Layout::from_size_align(size, size) {
        Ok(layout) => layout,
        Err(_) => panic!("size class must be a power of two"),
    }
}

/// slab 캐시가 담당하는 크기 클래스. 크기와 정렬이 같으며 2의 거듭제곱이다.
/// 정렬을 반영한 크기가 이보다 크면 연속 페이지로 직접 할당한다.
const SIZE_CLASSES: [Layout; 8] = [
    class(8),
    class(16),
    class(32),
    class(64),
    class(128),
    class(256),
    class(512),
    class(1024),
];

/// 크기 클래스마다 남겨 둘 empty slab 수
const EMPTY_SLABS_TO_KEEP: usize = 1;

type Page<S, P> = <P as PageAllocator<S>>::Page;
type PageRange<S, P> = <P as PageRangeAllocator<S>>::PageRange;
type Caches<S, P> = [SlabCache<Page<S, P>>; SIZE_CLASSES.len()];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum KmallocInitError {
    /// 페이지 크기가 크기 클래스용 slab 캐시를 만들 수 없는 크기다.
    Cache(SlabCacheInitError),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum KmallocError<E> {
    /// 페이지 크기보다 큰 정렬을 요청했다.
    UnsupportedAlignment,
    /// 필요한 페이지 수를 계산할 수 없을 만큼 크다.
    TooLarge,
    /// 페이지 할당기가 실패했다.
    Page(E),
    /// 페이지 할당기가 페이지 크기나 요청 정렬에 맞지 않는 페이지를 돌려주었다.
    /// 받은 페이지는 페이지 할당기에 반환한 상태다.
    MisalignedPage,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum KfreeError<E> {
    /// 큰 할당 경로에서 포인터와 `Layout`으로 페이지 범위를 만들지 못했다.
    InvalidAddress,
    /// 페이지 할당기가 반환을 거부했다.
    Page(E),
}

impl<E> From<SlabAllocError<E>> for KmallocError<E> {
    fn from(error: SlabAllocError<E>) -> Self {
        match error {
            SlabAllocError::Page(error) => Self::Page(error),
            SlabAllocError::MisalignedPage => Self::MisalignedPage,
        }
    }
}

/// 크기 클래스별 SLAB 캐시와 연속 페이지 할당을 조합한 바이트 할당기다.
///
/// 정렬을 반영한 크기가 가장 큰 크기 클래스 이하면 해당 클래스의 slab 캐시에서 할당하고,
/// 그보다 크면 `S` 크기 페이지를 연속으로 할당해 반환한다. 큰 할당을 해제할 때는
/// 포인터와 `Layout`으로 페이지 범위를 다시 만들어 페이지 할당기에 돌려준다.
/// 크기 0 요청은 가장 작은 크기 클래스로 처리한다.
///
/// 할당기를 drop해도 slab 페이지와 해제되지 않은 큰 할당은 반환되지 않는다.
pub struct Kmalloc<S, P>
where
    S: PageSize,
    P: PageReclaimer<S> + PageRangeReclaimer<S>,
{
    /// 불변식: 모든 캐시는 `pages`만을 페이지 할당기로 사용한다.
    caches: Caches<S, P>,
    pages: P,
    _size: PhantomData<S>,
}

impl<S, P> Kmalloc<S, P>
where
    S: PageSize,
    P: PageReclaimer<S> + PageRangeReclaimer<S>,
{
    /// 페이지 할당기를 넘겨받아 slab이 없는 빈 할당기를 만든다.
    pub fn new(pages: P) -> Result<Self, KmallocInitError> {
        let [c0, c1, c2, c3, c4, c5, c6, c7] =
            SIZE_CLASSES.map(|layout| SlabCache::new(layout).map_err(KmallocInitError::Cache));
        Ok(Self {
            caches: [c0?, c1?, c2?, c3?, c4?, c5?, c6?, c7?],
            pages,
            _size: PhantomData,
        })
    }

    /// `layout`을 만족하는 메모리를 할당한다. 반환한 메모리는 초기화되어 있지 않다.
    pub fn allocate(&mut self, layout: Layout) -> Result<NonNull<u8>, KmallocError<P::Error>> {
        match Self::class_cache(&mut self.caches, layout) {
            // SAFETY: 구조체 불변식에 따라 이 캐시는 항상 `self.pages`를 페이지 할당기로 사용한다.
            Some(cache) => Ok(unsafe { cache.allocate(&mut self.pages) }?),
            None => self.allocate_large(layout),
        }
    }

    /// 할당한 메모리를 반환한다.
    ///
    /// # Safety
    /// `ptr`은 이 할당기의 `allocate`가 같은 `layout`으로 반환했고 아직 해제되지 않은
    /// 포인터여야 하며, 이 호출 이후 해당 메모리에 대한 접근이 없어야 한다.
    pub unsafe fn deallocate(
        &mut self,
        ptr: NonNull<u8>,
        layout: Layout,
    ) -> Result<(), KfreeError<P::Error>> {
        match Self::class_cache(&mut self.caches, layout) {
            Some(cache) => {
                // SAFETY: 같은 `layout`은 같은 크기 클래스로 가므로 `ptr`은 이 캐시가 반환한 살아 있는 객체다.
                // 호출자가 이후 접근이 없음을 보장한다.
                unsafe { cache.deallocate(ptr) };
                Ok(())
            }
            // SAFETY: 같은 `layout`은 큰 할당 경로로 가므로 `deallocate_large`의 조건과 같다.
            None => unsafe { self.deallocate_large(ptr, layout) },
        }
    }

    /// 크기 클래스마다 empty slab을 일정 수만 남기고 페이지 할당기에 반환한다.
    ///
    /// 반환이 실패하면 그 클래스에서 멈추고 오류를 반환한다. 그 전에 반환한 slab은 되돌리지 않는다.
    pub fn release_empty(&mut self) -> Result<(), P::Error> {
        for cache in &mut self.caches {
            // SAFETY: 구조체 불변식에 따라 이 캐시는 항상 `self.pages`를 페이지 할당기로 사용한다.
            unsafe { cache.release_empty(&mut self.pages, EMPTY_SLABS_TO_KEEP) }?;
        }
        Ok(())
    }

    /// `layout`이 들어갈 크기 클래스의 캐시를 구한다. 큰 할당 경로라면 `None`이다.
    ///
    /// 크기 클래스는 크기와 정렬이 같은 2의 거듭제곱이므로, `max(size, align)` 이상인 첫 클래스는
    /// 요청 크기와 정렬을 모두 만족한다.
    fn class_cache(caches: &mut Caches<S, P>, layout: Layout) -> Option<&mut SlabCache<Page<S, P>>> {
        let required = layout.size().max(layout.align());
        caches
            .iter_mut()
            .zip(SIZE_CLASSES)
            .find(|(_, class)| class.size() >= required)
            .map(|(cache, _)| cache)
    }

    /// 큰 할당에 필요한 페이지 수를 구한다. 크기 0이어도 한 페이지를 쓴다.
    fn large_page_count(layout: Layout) -> Option<usize> {
        let page_size = S::SIZE;
        layout
            .size()
            .max(1)
            .checked_add(page_size.checked_sub(1)?)?
            .checked_div(page_size)
    }

    fn allocate_large(&mut self, layout: Layout) -> Result<NonNull<u8>, KmallocError<P::Error>> {
        if layout.align() > S::SIZE {
            return Err(KmallocError::UnsupportedAlignment);
        }
        let count = Self::large_page_count(layout).ok_or(KmallocError::TooLarge)?;
        let range = self.pages.allocate_range(count).map_err(KmallocError::Page)?;

        let address: usize = range.start().start_address().into();
        // 해제 때 `VirtPage::from_start_address`로 페이지를 다시 만들 수 있도록 페이지 크기 정렬도 확인한다.
        let start = NonNull::new(core::ptr::with_exposed_provenance_mut::<u8>(address)).filter(|_| {
            address.is_multiple_of(S::SIZE) && address.is_multiple_of(layout.align())
        });

        match start {
            // `PageRangeAllocator` 계약에 따라 범위 전체가 읽기·쓰기 가능하게 매핑되어 있고 이 할당이 독점한다.
            // 직접 매핑 영역은 Rust 할당이 아니므로 노출된 출처(exposed provenance)로 포인터를 만든다.
            Some(start) => Ok(start),
            None => {
                // SAFETY: 방금 받은 범위로, 이 함수가 소유하며 아직 접근한 적이 없다.
                // 반환에 실패하면 범위가 누수될 뿐이므로 결과를 무시한다.
                let _ = unsafe { self.pages.deallocate_range(range) };
                Err(KmallocError::MisalignedPage)
            }
        }
    }

    /// # Safety
    /// `deallocate`의 조건을 따른다.
    unsafe fn deallocate_large(
        &mut self,
        ptr: NonNull<u8>,
        layout: Layout,
    ) -> Result<(), KfreeError<P::Error>> {
        let address = <Page<S, P> as VirtPage>::Address::try_from(ptr.addr().get())
            .map_err(|_| KfreeError::InvalidAddress)?;
        let start = Page::<S, P>::from_start_address(address).ok_or(KfreeError::InvalidAddress)?;
        let count = Self::large_page_count(layout).ok_or(KfreeError::InvalidAddress)?;
        let range = PageRange::<S, P>::from_start_and_count(start, count)
            .ok_or(KfreeError::InvalidAddress)?;

        // SAFETY: 호출자 계약에 따라 `ptr`은 같은 `layout`으로 `allocate_large`가 반환한 시작 주소이므로,
        // 같은 시작 페이지와 페이지 수로 다시 만든 `range`는 그때 할당한 범위와 같다.
        // 이 할당기가 그 할당을 소유하며, 호출자가 이후 접근이 없음을 보장한다.
        unsafe { self.pages.deallocate_range(range) }.map_err(KfreeError::Page)
    }
}
