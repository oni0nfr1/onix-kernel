//! 부팅 중에 실행하는 커널 구성 요소의 자체 검사.

use alloc::{boxed::Box, collections::TryReserveError, vec::Vec};

use kernel_direct_map::DirectMapError;
use kernel_memory::page::{
    PageSize, PhysFrameRange as _,
    alloc::{FrameAllocator, FrameRangeAllocator, FrameRangeReclaimer, FrameReclaimer},
};
use x86_64::memory::page::{
    Size4KiB,
    alloc::{FrameAlloc, FrameAllocError},
};

use crate::memory::{HhdmTranslation, KernelLocalHeap};

/// 프레임 할당 검사가 실패한 단계
#[derive(Debug)]
#[allow(dead_code, reason = "필드는 부팅 로그의 Debug 출력으로만 읽는다")]
pub(super) enum FrameTestError {
    Allocate(FrameAllocError),
    Deallocate(FrameAllocError),
    /// 이미 반환한 프레임을 다시 반환했을 때 `AlreadyFree`가 아닌 결과가 나왔다.
    DoubleFreeNotDetected(Result<(), FrameAllocError>),
    /// 할당한 범위의 프레임 수가 요청과 다르다.
    RangeLengthMismatch { requested: usize, allocated: usize },
}

/// 페이지 크기 `S`의 프레임 하나를 할당하고 반환한 뒤, 같은 프레임의 이중 반환이
/// 거부되는지 확인한다. 검사에 쓴 프레임은 빈 상태로 할당기에 돌아간다.
pub(super) fn frame_allocation<S: PageSize>(
    allocator: &mut FrameAlloc<'_, HhdmTranslation<'_>>,
) -> Result<(), FrameTestError> {
    let frame = FrameAllocator::<S>::allocate(allocator).map_err(FrameTestError::Allocate)?;

    // SAFETY: frame은 방금 이 할당기에서 받은 할당이며 이 함수가 소유한다.
    // 이 프레임에 대한 매핑을 만들지 않았고 CPU나 장치가 접근한 적도 없다.
    unsafe { FrameReclaimer::<S>::deallocate(allocator, frame) }
        .map_err(FrameTestError::Deallocate)?;

    // SAFETY: frame은 바로 위에서 반환되었고, 단일 실행 흐름인 이 사이에 다시 할당된 적이
    // 없으므로 할당기의 현재 할당에 해당하지 않는다. 따라서 소유와 접근 종료 조건이 없다.
    match unsafe { FrameReclaimer::<S>::deallocate(allocator, frame) } {
        Err(FrameAllocError::AlreadyFree) => Ok(()),
        other => Err(FrameTestError::DoubleFreeNotDetected(other)),
    }
}

/// 페이지 크기 `S`의 연속 프레임 여러 개를 할당하고 반환한 뒤, 같은 범위의 이중 반환이
/// 거부되는지 확인한다. 검사에 쓴 프레임은 빈 상태로 할당기에 돌아간다.
pub(super) fn frame_range_allocation<S: PageSize>(
    allocator: &mut FrameAlloc<'_, HhdmTranslation<'_>>,
) -> Result<(), FrameTestError> {
    const COUNT: usize = 3;

    let range = FrameRangeAllocator::<S>::allocate_range(allocator, COUNT)
        .map_err(FrameTestError::Allocate)?;
    if range.len() != COUNT {
        // SAFETY: range는 방금 이 할당기에서 받은 할당이며 이 함수가 소유한다. 매핑하거나 접근한 적이 없다.
        // 검사가 이미 실패했으므로 반환 결과는 무시한다.
        let _ = unsafe { FrameRangeReclaimer::<S>::deallocate_range(allocator, range) };
        return Err(FrameTestError::RangeLengthMismatch {
            requested: COUNT,
            allocated: range.len(),
        });
    }

    // SAFETY: range는 방금 이 할당기에서 받은 할당이며 이 함수가 소유한다.
    // 이 범위에 대한 매핑을 만들지 않았고 CPU나 장치가 접근한 적도 없다.
    unsafe { FrameRangeReclaimer::<S>::deallocate_range(allocator, range) }
        .map_err(FrameTestError::Deallocate)?;

    // SAFETY: range는 바로 위에서 반환되었고, 단일 실행 흐름인 이 사이에 다시 할당된 적이
    // 없으므로 할당기의 현재 할당에 해당하지 않는다. 따라서 소유와 접근 종료 조건이 없다.
    match unsafe { FrameRangeReclaimer::<S>::deallocate_range(allocator, range) } {
        Err(FrameAllocError::AlreadyFree) => Ok(()),
        other => Err(FrameTestError::DoubleFreeNotDetected(other)),
    }
}

/// 지역 힙 검사가 실패한 단계
#[derive(Debug)]
#[allow(dead_code, reason = "필드는 부팅 로그의 Debug 출력으로만 읽는다")]
pub(super) enum HeapTestError {
    /// `Vec` 용량을 확보하지 못했다.
    Reserve(TryReserveError),
    /// `Box`를 할당하지 못했다.
    BoxAllocation,
    /// 기록한 값을 다시 읽었을 때 달라졌다.
    ContentMismatch(&'static str),
    /// empty slab을 페이지 할당기에 반환하지 못했다.
    ReleaseEmpty(DirectMapError<FrameAllocError>),
}

/// 검사용 값. 인덱스마다 다른 비트 패턴을 만든다.
fn pattern(index: usize) -> u64 {
    (index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
}

/// 지역 힙으로 다음을 확인한다.
///
/// - 작은 객체 여러 개(`Box`): slab 경로
/// - 원소를 계속 추가하며 커지는 `Vec`: 여러 크기 클래스를 거쳐 큰 할당 경로까지
/// - 여러 페이지 크기의 `Vec` 버퍼: 큰 할당 경로
///
/// 각 경우에 기록한 값을 다시 읽어 확인하고, 끝나면 모두 해제한 뒤 empty slab을 반환한다.
pub(super) fn heap_allocation(heap: &KernelLocalHeap<'_, '_>) -> Result<(), HeapTestError> {
    /// 작은 `Box` 수. 64바이트 이하 클래스의 slab 여러 개를 채운다.
    const BOX_COUNT: usize = 512;
    /// 원소를 하나씩 추가할 `Vec<u64>`의 최종 길이(32KiB)
    const GROWING_LEN: usize = 4096;
    /// 큰 할당 경로로 가는 버퍼 크기. 페이지 경계에 맞지 않는 크기로 고른다.
    const BUFFER_LEN: usize = 3 * Size4KiB::SIZE + 100;

    // 1. slab 경로: 작은 객체 여러 개
    let mut boxes = Vec::new_in(heap);
    boxes.try_reserve_exact(BOX_COUNT).map_err(HeapTestError::Reserve)?;
    for index in 0..BOX_COUNT {
        let value = Box::try_new_in(pattern(index), heap).map_err(|_| HeapTestError::BoxAllocation)?;
        // 용량을 미리 확보했으므로 재할당하지 않는다.
        boxes.push(value);
    }
    if !boxes.iter().enumerate().all(|(index, value)| **value == pattern(index)) {
        return Err(HeapTestError::ContentMismatch("small boxes"));
    }
    drop(boxes);

    // 2. 재할당으로 여러 크기 클래스를 거쳐 큰 할당 경로까지 커지는 Vec
    let mut growing = Vec::new_in(heap);
    for index in 0..GROWING_LEN {
        growing.try_reserve(1).map_err(HeapTestError::Reserve)?;
        growing.push(pattern(index));
    }
    if !growing.iter().enumerate().all(|(index, &value)| value == pattern(index)) {
        return Err(HeapTestError::ContentMismatch("growing vec"));
    }
    drop(growing);

    // 3. 큰 할당 경로: 여러 페이지에 걸친 버퍼
    let mut buffer = Vec::new_in(heap);
    buffer.try_reserve_exact(BUFFER_LEN).map_err(HeapTestError::Reserve)?;
    // 용량을 미리 확보했으므로 재할당하지 않는다.
    buffer.extend((0..BUFFER_LEN).map(|index| (index % 251) as u8));
    if !buffer.iter().enumerate().all(|(index, &byte)| byte == (index % 251) as u8) {
        return Err(HeapTestError::ContentMismatch("multi-page buffer"));
    }
    drop(buffer);

    heap.release_empty().map_err(HeapTestError::ReleaseEmpty)
}
