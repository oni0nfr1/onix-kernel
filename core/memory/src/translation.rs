use crate::{
    address::{PhysAddress, VirtAddress},
    page::{PageSize, PhysFrame, PhysFrameRange, VirtPage, VirtPageRange},
};

pub trait PhysToVirt {
    type Phys: PhysAddress;
    type Virt: VirtAddress;

    /// 물리 메모리 주소를 가상 메모리 주소로 변환한다.
    fn to_virt(&self, address: Self::Phys) -> Option<Self::Virt>;
}

pub trait FrameToPage<S>: PhysToVirt 
    where S: PageSize,
{
    type Frame: PhysFrame<Address = Self::Phys, Size = S>;
    type Page: VirtPage<Address = Self::Virt, Size = S>;

    type FrameRange: PhysFrameRange<Frame = Self::Frame>;
    type PageRange: VirtPageRange<Page = Self::Page>;

    /// 물리 프레임 위치를 가상 페이지 위치로 변환한다.
    fn to_page(&self, frame: Self::Frame) -> Option<Self::Page>;

    /// 연속된 물리 프레임들을 그에 대응되는 연속된 가상 페이지 범위로 변환한다.
    fn to_page_range(&self, frame_range: Self::FrameRange) -> Option<Self::PageRange>;
}

pub trait VirtToPhys {
    type Phys: PhysAddress;
    type Virt: VirtAddress;
    
    /// 가상 메모리 주소를 물리 메모리 주소로 변환한다.
    fn to_phys(&self, address: Self::Virt) -> Option<Self::Phys>;
}

pub trait PageToFrame<S>: VirtToPhys
    where S: PageSize
{
    type Frame: PhysFrame<Address = Self::Phys, Size = S>;
    type Page: VirtPage<Address = Self::Virt, Size = S>;
    
    type FrameRange: PhysFrameRange<Frame = Self::Frame>;
    type PageRange: VirtPageRange<Page = Self::Page>;

    /// 가상 페이지 위치를 물리 프레임 위치로 변환한다.
    fn to_frame(&self, page: Self::Page) -> Option<Self::Frame>;

    /// 연속된 가상 페이지들을 그에 대응되는 연속된 물리 프레임 범위로 변환한다.
    fn to_frame_range(&self, page_range: Self::PageRange) -> Option<Self::FrameRange>;
}