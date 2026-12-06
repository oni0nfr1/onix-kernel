use super::{PageSize, PhysFrame, PhysFrameRange, VirtPage, VirtPageRange};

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

/// 읽기·쓰기 가능하게 매핑된 가상 페이지를 하나씩 공급한다.
///
/// # Safety
///
/// 구현자는 `allocate`가 반환한 페이지에 대해 다음을 보장해야 한다.
/// - 페이지 전체가 현재 주소 공간에서 읽기·쓰기 가능하게 매핑되어 있고, 그 매핑은
///   페이지가 이 할당기에 반환될 때까지 유지된다.
/// - 페이지가 반환되기 전까지 같은 메모리를 다른 할당으로 공급하지 않으며,
///   할당기 자신도 그 메모리에 접근하지 않는다.
pub unsafe trait PageAllocator<S: PageSize> {
    type Page: VirtPage<Size = S>;
    type Error;

    fn allocate(&mut self) -> Result<Self::Page, Self::Error>;
}

/// 할당한 페이지를 다시 사용할 수 있게 반환받는다.
pub trait PageReclaimer<S: PageSize>: PageAllocator<S> {
    /// # Safety
    ///
    /// `page`가 이 할당기의 현재 할당에 해당한다면 해당 할당을 소유해야 하며,
    /// 그 페이지에 대한 접근을 모두 종료해야 한다.
    unsafe fn deallocate(&mut self, page: Self::Page) -> Result<(), Self::Error>;
}

/// 가상 주소가 연속된 페이지들을 공급한다.
///
/// # Safety
///
/// 구현자는 `allocate_range`가 반환한 범위 전체에 대해 [`PageAllocator`]와 같은 조건을 보장해야 한다.
pub unsafe trait PageRangeAllocator<S: PageSize>: PageAllocator<S> {
    type PageRange: VirtPageRange<Page = Self::Page>;

    fn allocate_range(&mut self, count: usize) -> Result<Self::PageRange, Self::Error>;
}

/// 할당한 연속된 페이지들을 다시 사용할 수 있게 반환받는다.
pub trait PageRangeReclaimer<S: PageSize>: PageRangeAllocator<S> {
    /// # Safety
    ///
    /// `range`가 이 할당기의 현재 할당에 해당한다면 해당 할당을 소유해야 하며,
    /// 그 범위에 대한 접근을 모두 종료해야 한다.
    unsafe fn deallocate_range(&mut self, range: Self::PageRange) -> Result<(), Self::Error>;
}
