//! 직접 매핑(HHDM 등)을 이용해 물리 프레임 할당기를 가상 페이지 할당기로 바꾸는 어댑터.

#![no_std]

use kernel_memory::{
    page::{
        PageSize,
        alloc::{
            FrameAllocator, FrameRangeAllocator, FrameRangeReclaimer, FrameReclaimer,
            PageAllocator, PageRangeAllocator, PageRangeReclaimer, PageReclaimer,
        },
    },
    translation::{FrameToPage, PageToFrame},
};

/// 프레임 할당기로 받은 프레임을 직접 매핑의 가상 페이지로 바꿔 공급한다.
///
/// 페이지 크기마다 따로 만들 필요가 없도록 크기 `S`를 타입 인자로 두지 않는다.
/// `A`와 `T`가 지원하는 모든 크기에 대해 페이지 할당기 트레잇을 구현한다.
///
/// 이 공급원의 현재 할당은 감싼 프레임 할당기의 현재 할당(이 공급원을 만들기 전에 이루어진 것 포함)에
/// 대응하는 페이지 전체다. 따라서 페이지 반환 트레잇의 계약에 따라, 다른 곳에서 할당받은 프레임에
/// 대응하는 페이지를 반환하려면 호출자가 그 할당을 소유해야 한다.
pub struct DirectMapPages<A, T> {
    frames: A,
    translation: T,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DirectMapError<E> {
    /// 프레임 할당기가 실패했다.
    Frame(E),
    /// 프레임이나 페이지를 상대 주소로 변환하지 못했다.
    ///
    /// - 해제 중: 이 공급원이 공급하지 않은 페이지를 넘긴 경우 등에 발생한다.
    ///   아무것도 반환하지 않은 상태다.
    /// - 할당 중: [`DirectMapPages::new`]의 계약을 지키면 발생하지 않는다. 계약 위반을
    ///   감지하면 받은 프레임을 프레임 할당기에 돌려준 뒤 이 오류를 반환한다.
    Translation,
}

impl<A, T> DirectMapPages<A, T> {
    /// # Safety
    ///
    /// - `frames`가 돌려주는 프레임과 프레임 범위는 이 공급원이 독점적으로 쓸 수 있는 RAM이어야 한다.
    /// - `frames`가 돌려주는 모든 프레임과 프레임 범위에 대해 `translation`의 `to_page`와
    ///   `to_page_range`는 `Some`을 반환해야 한다.
    /// - 그렇게 돌려받은 가상 페이지는 현재 주소 공간에서 읽기·쓰기 가능하게 연속으로 매핑되어 있어야 하며,
    ///   그 매핑은 이 공급원과 이 공급원이 공급한 페이지를 쓰는 동안 유지되어야 한다.
    /// - `translation`의 `FrameToPage`와 `PageToFrame`은 서로의 역변환이어야 한다.
    pub unsafe fn new(frames: A, translation: T) -> Self {
        Self { frames, translation }
    }

    /// 감싼 프레임 할당기와 변환기를 돌려받는다.
    ///
    /// 이 공급원이 공급한 페이지 중 아직 반환되지 않은 것은 계속 프레임 할당기의 할당으로 남는다.
    pub fn into_parts(self) -> (A, T) {
        (self.frames, self.translation)
    }
}

// SAFETY: `allocate`는 프레임 할당기에서 새로 받은 프레임의 변환 결과만 반환한다.
// - `new`의 계약에 따라 그 프레임은 이 공급원이 독점하는 RAM이고, 변환 결과 페이지는 현재 주소 공간에서
//   읽기·쓰기 가능하게 매핑되어 있으며 이 공급원을 쓰는 동안 매핑이 유지된다.
// - 프레임 할당기는 프레임이 반환되기 전까지 같은 프레임을 다시 주지 않고, `FrameToPage`와
//   `PageToFrame`이 서로의 역변환이므로 서로 다른 프레임은 서로 다른 페이지가 된다. 따라서 페이지가
//   반환되기 전까지 같은 메모리가 다른 할당으로 공급되지 않는다.
// - 이 공급원과 프레임 할당기 모두 공급한 페이지의 메모리에 접근하지 않는다.
//   (프레임 할당기는 `new`의 계약에 따라 할당된 프레임에 접근하지 않는다.)
unsafe impl<S, A, T> PageAllocator<S> for DirectMapPages<A, T>
where
    S: PageSize,
    A: FrameReclaimer<S>,
    T: FrameToPage<S, Frame = A::Frame>,
{
    type Page = <T as FrameToPage<S>>::Page;
    type Error = DirectMapError<A::Error>;

    fn allocate(&mut self) -> Result<Self::Page, Self::Error> {
        let frame = self.frames.allocate().map_err(DirectMapError::Frame)?;
        match self.translation.to_page(frame) {
            Some(page) => Ok(page),
            None => {
                // SAFETY: 방금 받은 프레임으로, 이 함수가 소유하며 아직 매핑하거나 접근한 적이 없다.
                // 반환에 실패하면 프레임이 누수될 뿐이므로 결과를 무시한다.
                let _ = unsafe { self.frames.deallocate(frame) };
                Err(DirectMapError::Translation)
            }
        }
    }
}

impl<S, A, T> PageReclaimer<S> for DirectMapPages<A, T>
where
    S: PageSize,
    A: FrameReclaimer<S>,
    T: FrameToPage<S, Frame = A::Frame>
        + PageToFrame<S, Frame = A::Frame, Page = <T as FrameToPage<S>>::Page>,
{
    unsafe fn deallocate(&mut self, page: Self::Page) -> Result<(), Self::Error> {
        let frame = self
            .translation
            .to_frame(page)
            .ok_or(DirectMapError::Translation)?;
        // SAFETY: 변환이 서로의 역변환이므로 `frame`이 프레임 할당기의 현재 할당이면 `page`는 이 공급원의
        // 현재 할당이다. 그 경우 호출자가 `page`의 할당을 소유하고 접근을 모두 끝냈으므로 `frame`도 그렇다.
        // 직접 매핑은 이 할당을 위해 만든 매핑이 아니므로 지울 매핑이 없다.
        unsafe { self.frames.deallocate(frame) }.map_err(DirectMapError::Frame)
    }
}

// SAFETY: `PageAllocator` 구현과 같은 근거가 범위 전체에 대해 성립한다. 프레임 범위는 연속이고
// `new`의 계약에 따라 `to_page_range`의 결과는 연속으로 매핑된 같은 메모리를 가리킨다.
unsafe impl<S, A, T> PageRangeAllocator<S> for DirectMapPages<A, T>
where
    S: PageSize,
    A: FrameReclaimer<S> + FrameRangeReclaimer<S>,
    T: FrameToPage<S, Frame = <A as FrameAllocator<S>>::Frame, FrameRange = <A as FrameRangeAllocator<S>>::FrameRange>,
{
    type PageRange = <T as FrameToPage<S>>::PageRange;

    fn allocate_range(&mut self, count: usize) -> Result<Self::PageRange, Self::Error> {
        let range = self
            .frames
            .allocate_range(count)
            .map_err(DirectMapError::Frame)?;
        match self.translation.to_page_range(range) {
            Some(pages) => Ok(pages),
            None => {
                // SAFETY: 방금 받은 범위로, 이 함수가 소유하며 아직 매핑하거나 접근한 적이 없다.
                // 반환에 실패하면 범위가 누수될 뿐이므로 결과를 무시한다.
                let _ = unsafe { self.frames.deallocate_range(range) };
                Err(DirectMapError::Translation)
            }
        }
    }
}

impl<S, A, T> PageRangeReclaimer<S> for DirectMapPages<A, T>
where
    S: PageSize,
    A: FrameReclaimer<S> + FrameRangeReclaimer<S>,
    T: FrameToPage<S, Frame = <A as FrameAllocator<S>>::Frame, FrameRange = <A as FrameRangeAllocator<S>>::FrameRange>
        + PageToFrame<
            S,
            Frame = <A as FrameAllocator<S>>::Frame,
            FrameRange = <A as FrameRangeAllocator<S>>::FrameRange,
            Page = <T as FrameToPage<S>>::Page,
            PageRange = <T as FrameToPage<S>>::PageRange,
        >,
{
    unsafe fn deallocate_range(&mut self, range: Self::PageRange) -> Result<(), Self::Error> {
        let frames = self
            .translation
            .to_frame_range(range)
            .ok_or(DirectMapError::Translation)?;
        // SAFETY: `PageReclaimer::deallocate` 구현과 같은 근거가 범위 전체에 대해 성립한다.
        unsafe { self.frames.deallocate_range(frames) }.map_err(DirectMapError::Frame)
    }
}
