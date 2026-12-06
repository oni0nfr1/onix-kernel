mod common;

use std::{alloc::Layout, ptr::NonNull};

use common::{FakePageError, FakePages, PAGE_SIZE, Size4K};
use slab::kmalloc::{KfreeError, Kmalloc, KmallocError};

type Alloc = Kmalloc<Size4K, FakePages>;

fn kmalloc(limit: usize) -> Alloc {
    Kmalloc::new(FakePages::new(limit)).unwrap()
}

fn layout(size: usize, align: usize) -> Layout {
    Layout::from_size_align(size, align).unwrap()
}

#[test]
fn small_requests_share_slab_pages() {
    let mut heap = kmalloc(64);
    let a = heap.allocate(layout(24, 8)).unwrap();
    let b = heap.allocate(layout(30, 8)).unwrap();
    // 둘 다 32바이트 클래스로 가므로 같은 slab 페이지를 쓴다.
    assert_eq!(a.addr().get() / PAGE_SIZE, b.addr().get() / PAGE_SIZE);
    assert!(b.addr().get().abs_diff(a.addr().get()) >= 32);
}

#[test]
fn alignment_selects_large_enough_class() {
    let mut heap = kmalloc(64);
    for align in [8, 16, 64, 256, 1024] {
        let ptr = heap.allocate(layout(1, align)).unwrap();
        assert!(ptr.addr().get().is_multiple_of(align), "align {align}");
        unsafe { heap.deallocate(ptr, layout(1, align)) }.unwrap();
    }
}

#[test]
fn zero_sized_request_uses_smallest_class() {
    let mut heap = kmalloc(4);
    let ptr = heap.allocate(layout(0, 1)).unwrap();
    unsafe { heap.deallocate(ptr, layout(0, 1)) }.unwrap();
}

#[test]
fn large_request_round_trips_whole_pages() {
    let mut heap = kmalloc(16);
    let request = layout(PAGE_SIZE + 1, 8);
    let ptr = heap.allocate(request).unwrap();
    assert!(ptr.addr().get().is_multiple_of(PAGE_SIZE));
    unsafe { ptr.as_ptr().write_bytes(0xAB, request.size()) };

    unsafe { heap.deallocate(ptr, request) }.unwrap();
    heap.release_empty().unwrap();
}

#[test]
fn large_alignment_beyond_class_uses_pages() {
    let mut heap = kmalloc(16);
    let request = layout(16, 2048);
    let ptr = heap.allocate(request).unwrap();
    assert!(ptr.addr().get().is_multiple_of(2048));
    unsafe { heap.deallocate(ptr, request) }.unwrap();
}

#[test]
fn rejects_alignment_larger_than_page() {
    let mut heap = kmalloc(16);
    assert_eq!(
        heap.allocate(layout(8, PAGE_SIZE * 2)),
        Err(KmallocError::UnsupportedAlignment)
    );
}

#[test]
fn propagates_page_exhaustion() {
    let mut heap = kmalloc(1);
    assert_eq!(
        heap.allocate(layout(PAGE_SIZE * 2, 8)),
        Err(KmallocError::Page(FakePageError::OutOfPages))
    );
}

#[test]
fn large_free_with_unaligned_pointer_is_rejected() {
    let mut heap = kmalloc(4);
    let request = layout(PAGE_SIZE * 2, 8);
    let ptr = heap.allocate(request).unwrap();
    let inside = unsafe { NonNull::new_unchecked(ptr.as_ptr().add(8)) };
    assert_eq!(unsafe { heap.deallocate(inside, request) }, Err(KfreeError::InvalidAddress));
    unsafe { heap.deallocate(ptr, request) }.unwrap();
}

#[test]
fn mixed_workload_keeps_contents_and_returns_every_page() {
    let mut heap = kmalloc(256);
    let sizes = [1, 7, 8, 13, 31, 64, 100, 255, 512, 700, 1024, 1500, 4096, 9000];

    let mut live: Vec<(NonNull<u8>, Layout, u8)> = Vec::new();
    for round in 0..6u8 {
        for (i, &size) in sizes.iter().enumerate() {
            let request = layout(size, 1 << (i % 4));
            let ptr = heap.allocate(request).unwrap();
            let tag = round.wrapping_mul(31).wrapping_add(i as u8);
            unsafe { ptr.as_ptr().write_bytes(tag, size) };
            live.push((ptr, request, tag));
        }
        // 절반을 풀어 slab이 partial과 full 사이를 오가게 한다.
        let mut index = 0;
        live.retain(|&(ptr, request, tag)| {
            index += 1;
            if index % 2 == 0 {
                return true;
            }
            let bytes = unsafe { std::slice::from_raw_parts(ptr.as_ptr(), request.size()) };
            assert!(bytes.iter().all(|&b| b == tag), "contents corrupted");
            unsafe { heap.deallocate(ptr, request) }.unwrap();
            false
        });
    }

    for (ptr, request, tag) in live {
        let bytes = unsafe { std::slice::from_raw_parts(ptr.as_ptr(), request.size()) };
        assert!(bytes.iter().all(|&b| b == tag), "contents corrupted");
        unsafe { heap.deallocate(ptr, request) }.unwrap();
    }
    heap.release_empty().unwrap();
}
