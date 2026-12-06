//! 부팅 중에 실행하는 커널 구성 요소의 자체 검사.

use kernel_memory::page::{
    PageSize, PhysFrameRange as _,
    alloc::{FrameAllocator, FrameRangeAllocator, FrameRangeReclaimer, FrameReclaimer},
};
use x86_64::memory::page::alloc::{FrameAlloc, FrameAllocError};

use crate::memory::HhdmTranslation;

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
