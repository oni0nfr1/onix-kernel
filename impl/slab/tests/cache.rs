mod common;

use std::{alloc::Layout, collections::BTreeSet, ptr::NonNull};

use common::{FakePageError, FakePages, PAGE_SIZE, Page};
use slab::cache::{SlabAllocError, SlabCache, SlabCacheInitError};

fn cache(size: usize, align: usize) -> SlabCache<Page> {
    SlabCache::new(Layout::from_size_align(size, align).unwrap()).unwrap()
}

#[test]
fn small_objects_are_rounded_up_to_free_list_node() {
    let cache = cache(1, 1);
    let node = Layout::new::<Option<NonNull<u8>>>();
    assert_eq!(cache.object_layout(), Layout::from_size_align(node.size(), node.align()).unwrap());
}

#[test]
fn rejects_unusable_layouts() {
    assert_eq!(
        SlabCache::<Page>::new(Layout::from_size_align(8, PAGE_SIZE * 2).unwrap()).err(),
        Some(SlabCacheInitError::AlignmentTooLarge)
    );
    assert_eq!(
        SlabCache::<Page>::new(Layout::from_size_align(PAGE_SIZE, 8).unwrap()).err(),
        Some(SlabCacheInitError::ObjectTooLarge)
    );
}

#[test]
fn objects_are_distinct_aligned_and_writable() {
    let mut pages = FakePages::new(16);
    let mut cache = cache(48, 16);
    let size = cache.object_layout().size();
    let count = cache.objects_per_slab() * 3 + 1;

    let objects: Vec<NonNull<u8>> = (0..count)
        .map(|_| unsafe { cache.allocate(&mut pages) }.unwrap())
        .collect();
    assert_eq!(pages.used_pages(), 4);

    let addresses: BTreeSet<usize> = objects.iter().map(|p| p.addr().get()).collect();
    assert_eq!(addresses.len(), count);
    for pair in addresses.iter().collect::<Vec<_>>().windows(2) {
        assert!(pair[1] - pair[0] >= size, "objects overlap");
    }
    assert!(addresses.iter().all(|a| a.is_multiple_of(16)));

    // 서로 다른 값을 채운 뒤 덮어쓰이지 않았는지 확인한다. slab 헤더가 손상되면 이후 해제에서도 드러난다.
    for (i, object) in objects.iter().enumerate() {
        unsafe { object.as_ptr().write_bytes(i as u8, size) };
    }
    for (i, object) in objects.iter().enumerate() {
        let bytes = unsafe { std::slice::from_raw_parts(object.as_ptr(), size) };
        assert!(bytes.iter().all(|&b| b == i as u8));
    }

    for object in objects {
        unsafe { cache.deallocate(object) };
    }
    assert_eq!(cache.empty_slab_count(), 4);
    assert_eq!(unsafe { cache.release_empty(&mut pages, 1) }, Ok(3));
    assert_eq!(pages.used_pages(), 1);
    assert_eq!(unsafe { cache.release_empty(&mut pages, 0) }, Ok(1));
    assert_eq!(pages.used_pages(), 0);
}

#[test]
fn freed_object_is_reused_first() {
    let mut pages = FakePages::new(4);
    let mut cache = cache(32, 8);
    let first = unsafe { cache.allocate(&mut pages) }.unwrap();
    let _second = unsafe { cache.allocate(&mut pages) }.unwrap();
    unsafe { cache.deallocate(first) };
    assert_eq!(unsafe { cache.allocate(&mut pages) }.unwrap(), first);
}

#[test]
fn full_slab_moves_back_to_partial_on_free() {
    let mut pages = FakePages::new(4);
    let mut cache = cache(512, 8);
    let per_slab = cache.objects_per_slab();

    let objects: Vec<_> = (0..per_slab)
        .map(|_| unsafe { cache.allocate(&mut pages) }.unwrap())
        .collect();
    assert_eq!(pages.used_pages(), 1);

    // 가득 찬 slab에서 하나를 풀면 새 페이지 없이 그 자리를 다시 쓴다.
    unsafe { cache.deallocate(objects[per_slab / 2]) };
    assert_eq!(unsafe { cache.allocate(&mut pages) }.unwrap(), objects[per_slab / 2]);
    assert_eq!(pages.used_pages(), 1);
}

#[test]
fn propagates_page_allocation_failure() {
    let mut pages = FakePages::new(0);
    let mut cache = cache(64, 8);
    assert_eq!(
        unsafe { cache.allocate(&mut pages) },
        Err(SlabAllocError::Page(FakePageError::OutOfPages))
    );
}

#[test]
fn misaligned_page_is_returned_and_rejected() {
    let mut pages = FakePages::new(4);
    pages.misalign = true;
    let mut cache = cache(64, 8);
    assert_eq!(unsafe { cache.allocate(&mut pages) }, Err(SlabAllocError::MisalignedPage));
    assert_eq!(pages.used_pages(), 0);
}

#[test]
fn release_failure_keeps_slab() {
    struct Rejecting(FakePages);
    // SAFETY: 할당은 내부 `FakePages`에 그대로 위임한다.
    unsafe impl kernel_memory::page::alloc::PageAllocator<common::Size4K> for Rejecting {
        type Page = Page;
        type Error = FakePageError;
        fn allocate(&mut self) -> Result<Page, FakePageError> {
            self.0.allocate()
        }
    }
    impl kernel_memory::page::alloc::PageReclaimer<common::Size4K> for Rejecting {
        unsafe fn deallocate(&mut self, _page: Page) -> Result<(), FakePageError> {
            Err(FakePageError::NotAllocated)
        }
    }

    let mut pages = Rejecting(FakePages::new(4));
    let mut cache = cache(64, 8);
    let object = unsafe { cache.allocate(&mut pages) }.unwrap();
    unsafe { cache.deallocate(object) };
    assert_eq!(
        unsafe { cache.release_empty(&mut pages, 0) },
        Err(FakePageError::NotAllocated)
    );
    assert_eq!(cache.empty_slab_count(), 1);
    // 남은 slab은 그대로 쓸 수 있다.
    assert_eq!(unsafe { cache.allocate(&mut pages) }.unwrap(), object);
}
