/// 할당 가능한 물리 프레임을 하나씩 공급합니다.
pub trait FrameAllocator {
    type Frame;
    type Error;

    fn allocate(&mut self) -> Result<Self::Frame, Self::Error>;
}

/// 할당한 프레임을 다시 사용할 수 있게 반환받습니다.
pub trait FrameReclaimer: FrameAllocator {
    /// # Safety
    ///
    /// `frame`이 이 할당기의 현재 할당에 해당한다면 해당 할당을 소유해야 하며,
    /// 그 할당을 위해 만든 매핑과 CPU 및 장치의 접근을 모두 종료해야 합니다.
    unsafe fn deallocate(&mut self, frame: Self::Frame) -> Result<(), Self::Error>;
}
