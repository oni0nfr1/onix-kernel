//! kmain 안에서만 쓰는 지역 커널 힙.
//!
//! 전역 할당기(`#[global_allocator]`)를 도입하기 전에 `allocator_api`로 `Vec::new_in(&heap)`,
//! `Box::new_in(.., &heap)` 등을 실제 커널 메모리에서 검증하기 위한 임시 구성이다.

use core::{
    alloc::{AllocError, Allocator, GlobalAlloc, Layout},
    cell::RefCell,
    fmt::Debug,
    ptr::NonNull,
};

use kernel_memory::page::{
    PageSize,
    alloc::{PageAllocator, PageRangeReclaimer, PageReclaimer},
};
use kernel_slab::kmalloc::Kmalloc;

/// `Kmalloc`을 `RefCell`로 감싸 `&self`로 할당할 수 있게 한 단일 실행 흐름 전용 힙이다.
///
/// `Sync`가 아니므로 한 실행 흐름 안에서만 쓸 수 있다. 인터럽트 핸들러에서 이 힙을 쓰지 않는다.
/// 힙을 drop해도 페이지는 반환되지 않으므로, 이 힙이 돌려준 메모리는 힙이 사라진 뒤에도 유효하다.
pub(super) struct LocalHeap<S, P>
where
    S: PageSize,
    P: PageReclaimer<S> + PageRangeReclaimer<S>,
{
    inner: RefCell<Kmalloc<S, P>>,
}

impl<S, P> LocalHeap<S, P>
where
    S: PageSize,
    P: PageReclaimer<S> + PageRangeReclaimer<S>,
{
    pub(super) fn new(kmalloc: Kmalloc<S, P>) -> Self {
        Self {
            inner: RefCell::new(kmalloc),
        }
    }

    /// 크기 클래스마다 empty slab을 일정 수만 남기고 페이지 할당기에 반환한다.
    ///
    /// # Panics
    ///
    /// 힙이 이미 빌려진 상태(재진입)이면 panic한다. 이 힙의 사용 규칙을 어긴 버그다.
    pub(super) fn release_empty(&self) -> Result<(), P::Error> {
        let Ok(mut kmalloc) = self.inner.try_borrow_mut() else {
            panic!("local heap re-entered while releasing empty slabs");
        };
        kmalloc.release_empty()
    }
}

// SAFETY:
// - `allocate`는 `Kmalloc::allocate`가 반환한 블록을 요청 크기 그대로 돌려준다. `Kmalloc`은 페이지 할당기 계약에 따라
//   매핑된 독점 메모리에서 `layout`을 만족하는 블록을 내주며, 해제 전까지 같은 메모리를 다른 할당에 주지 않는다.
// - `Kmalloc`의 상태는 slab 페이지 안의 헤더와 자기 필드에만 있고 자기 자신을 가리키지 않으므로, 힙을 옮겨도 블록이
//   무효화되지 않는다. 힙을 drop해도 페이지를 반환하지 않으므로 블록은 계속 유효하다.
// - 힙의 복사본은 `&LocalHeap`뿐이며 모두 같은 `Kmalloc`을 쓴다.
unsafe impl<S, P> Allocator for LocalHeap<S, P>
where
    S: PageSize,
    P: PageReclaimer<S> + PageRangeReclaimer<S>,
    <P as PageAllocator<S>>::Error: Debug,
{
    /// 할당에 실패하거나 힙이 이미 빌려진 상태(재진입)이면 `AllocError`를 반환한다.
    fn allocate(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
        let mut kmalloc = self.inner.try_borrow_mut().map_err(|_| AllocError)?;
        let ptr = kmalloc.allocate(layout).map_err(|_| AllocError)?;
        // 크기 클래스로 올린 실제 크기가 아니라 요청 크기를 돌려준다. 그래야 해제 때 받는 `layout`이
        // 할당 때와 같아져서 `Kmalloc::deallocate`의 조건을 만족한다.
        Ok(NonNull::slice_from_raw_parts(ptr, layout.size()))
    }

    /// # Panics
    ///
    /// `Kmalloc::deallocate`가 오류를 반환하거나 힙이 이미 빌려진 상태(재진입)이면 panic한다.
    /// 둘 다 이 힙의 사용 규칙을 어긴 버그다.
    unsafe fn deallocate(&self, ptr: NonNull<u8>, layout: Layout) {
        let Ok(mut kmalloc) = self.inner.try_borrow_mut() else {
            panic!("local heap re-entered during deallocation");
        };
        // SAFETY: `Allocator::deallocate`의 계약에 따라 `ptr`은 이 힙이 현재 할당한 블록이다. `layout`은 그 블록에
        // 맞는다. 정렬은 같고, 크기는 요청 크기와 돌려준 길이(같은 값) 사이에 있으므로 할당 때의 `layout`과 같다.
        // 호출자는 이후 이 블록에 접근하지 않는다.
        if let Err(error) = unsafe { kmalloc.deallocate(ptr, layout) } {
            panic!("local heap failed to free {ptr:p} ({layout:?}): {error:?}");
        }
    }
}

/// 모든 할당을 거부하는 전역 할당기다.
///
/// `alloc` 크레이트를 링크한 바이너리에는 전역 할당기가 반드시 있어야 하므로, 실제 전역 힙을 도입하기 전까지
/// 자리만 채운다. `Vec::new()`처럼 전역 할당기를 쓰는 할당은 실패하며, 기본 할당 오류 처리에 따라 panic한다.
pub(super) struct RejectingGlobalAlloc;

// SAFETY: `alloc`은 항상 널을 반환해 할당 실패를 알린다. 이 할당기가 내준 메모리 블록이 없으므로
// 지켜야 할 블록의 유효성 조건도 없다.
unsafe impl GlobalAlloc for RejectingGlobalAlloc {
    unsafe fn alloc(&self, _layout: Layout) -> *mut u8 {
        core::ptr::null_mut()
    }

    unsafe fn dealloc(&self, _ptr: *mut u8, _layout: Layout) {
        // `GlobalAlloc::dealloc`의 계약상 `ptr`은 이 할당기가 내준 블록이어야 한다. 그런 블록이 없으므로
        // 이 함수는 계약을 지키는 호출로는 실행되지 않으며, 할 일이 없다.
    }
}
