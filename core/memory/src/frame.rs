use crate::page::{PageSize, PhysFrame, PhysFrameRange};

/// 할당 가능한 물리 프레임을 하나씩 공급한다.
pub trait FrameAllocator<S: PageSize> {
    type Frame: PhysFrame<Size = S>;
    type Error;

    fn allocate(&mut self) -> Result<Self::Frame, Self::Error>;
}

/// 할당한 프레임을 다시 사용할 수 있게 반환받는다.
pub trait FrameReclaimer<S: PageSize>: FrameAllocator<S> {
    /// # Safety
    ///
    /// `frame`이 이 할당기의 현재 할당에 해당한다면 해당 할당을 소유해야 하며,
    /// 그 할당을 위해 만든 매핑과 CPU 및 장치의 접근을 모두 종료해야 한다.
    unsafe fn deallocate(&mut self, frame: Self::Frame) -> Result<(), Self::Error>;
}

/// 할당 가능한 연속된 물리 프레임을 공급한다.
pub trait FrameRangeAllocator<S: PageSize>: FrameAllocator<S> {
    type FrameRange: PhysFrameRange<Frame = Self::Frame>;

    fn allocate_range(&mut self, count: usize) -> Result<Self::FrameRange, Self::Error>;
}

/// 할당한 연속된 프레임들을 다시 사용할 수 있게 반환받는다.
pub trait FrameRangeReclaimer<S: PageSize>: FrameRangeAllocator<S> {
    /// # Safety
    /// 
    /// `range`가 이 할당기의 현재 할당에 해당한다면 해당 할당을 소유해야 하며,
    /// 그 할당을 위해 만든 매핑과 CPU 및 장치의 접근을 모두 종료해야 한다.
    unsafe fn deallocate_range(&mut self, range: Self::FrameRange) -> Result<(), Self::Error>;
}