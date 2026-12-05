//! 사용 가능한 물리 메모리 영역마다 앞쪽 프레임에 비트맵을 두는 프레임 할당기.

use core::{ptr, slice};

use kernel_algorithm::bitmap::BitSlice;
use kernel_memory::{
    address::PhysAddress,
    page::{
        PageSize,
        alloc::{FrameAllocator, FrameRangeAllocator, FrameRangeReclaimer, FrameReclaimer},
    },
    translation::PhysToVirt,
};

use crate::memory::{
    address::{PhysAddr, VirtAddr},
    page::{PhysFrame, PhysFrameRange, Size4KiB},
};

const MAX_REGIONS: usize = 128;

/// 메타데이터 프레임 하나가 상태를 기록할 수 있는 4KiB 프레임 수
const BITS_PER_FRAME: usize = Size4KiB::SIZE * u8::BITS as usize;

/// 관리 영역 목록을 보관하고 각 영역의 앞쪽 프레임에 비트맵을 두는 할당기다.
///
/// 비트맵은 영역의 4KiB 프레임마다 비트 하나를 두며, 1은 사용 중(메타데이터 프레임 포함),
/// 0은 빈 프레임이다. 더 큰 페이지 크기의 프레임은 물리 주소가 그 크기에 정렬된
/// 연속 4KiB 프레임 구간으로 할당한다. 할당 하나는 항상 한 영역 안에 있다.
pub struct FrameAlloc<'map, M>
where
    M: PhysToVirt<Phys = PhysAddr, Virt = VirtAddr>,
{
    regions: [Option<PhysFrameRange<Size4KiB>>; MAX_REGIONS],
    region_count: usize,
    translation: &'map M,
    /// 다음 탐색을 시작할 영역의 인덱스
    next_region: usize,
    /// 다음 탐색을 시작할 영역 안 4KiB 프레임 인덱스
    next_frame: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FrameAllocInitError {
    UnorderedOrOverlappingRanges,
    InvalidMetadataMapping,
    TooManyRegions,
    NoUsableFrames,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FrameAllocError {
    /// 요청을 만족하는 빈 구간이 한 영역 안에 없다.
    OutOfFrames,
    /// 프레임 0개를 요청했다.
    EmptyRange,
    /// 반환한 프레임이 한 관리 영역 안에 온전히 들어 있지 않다.
    UnmanagedFrame,
    /// 반환한 프레임에 비트맵이 차지한 프레임이 포함되어 있다.
    MetadataFrame,
    /// 반환한 프레임에 이미 비어 있는 프레임이 포함되어 있다.
    AlreadyFree,
}

impl<'map, M> FrameAlloc<'map, M>
where
    M: PhysToVirt<Phys = PhysAddr, Virt = VirtAddr>,
{
    /// 입력 범위를 주소 순서로 받아 최대 128개 영역 앞쪽에 비트맵을 초기화한다.
    /// 비트맵만으로 가득 차는 영역은 건너뛰고, 모든 입력을 검증한 후 비트맵을 쓴다.
    ///
    /// # Safety
    ///
    /// 입력 범위는 할당기에 독점적으로 맡길 수 있는 사용 가능한 RAM이어야 한다.
    /// 반환한 프레임만 해당 할당의 소유자가 사용하고, 비트맵은 할당기만 접근해야 한다.
    /// 비트맵에 쓰는 각 영역의 앞부분은 `translation`이 돌려주는 가상 주소에 연속으로
    /// 매핑되어야 한다. 할당기를 사용하는 동안 같은 물리 주소는 같은 가상 주소로
    /// 변환되어야 하며, 그 가상 주소에서 같은 RAM을 읽고 쓸 수 있어야 한다.
    pub unsafe fn new(
        spaces: impl IntoIterator<Item = PhysFrameRange<Size4KiB>>,
        translation: &'map M,
    ) -> Result<Self, FrameAllocInitError> {
        let mut allocator = Self {
            regions: [None; MAX_REGIONS],
            region_count: 0,
            translation,
            next_region: 0,
            next_frame: 0,
        };

        let mut previous_end = 0;
        for range in spaces {
            if range.start().start_address().as_raw() < previous_end {
                return Err(FrameAllocInitError::UnorderedOrOverlappingRanges);
            }
            previous_end = range.end_exclusive();

            if Self::metadata_frame_count(range) >= range.frame_count() {
                continue;
            }

            let slot = allocator
                .regions
                .get_mut(allocator.region_count)
                .ok_or(FrameAllocInitError::TooManyRegions)?;
            Self::validate_bitmap_mapping(translation, range)?;
            *slot = Some(range);
            allocator.region_count += 1;
        }

        if allocator.region_count == 0 {
            return Err(FrameAllocInitError::NoUsableFrames);
        }

        for range in allocator.regions.iter().flatten().copied() {
            let Some(bitmap) = Self::bitmap_start(translation, range) else {
                // 위의 검증에서 같은 변환이 성공한 영역만 regions에 들어간다.
                unreachable!("validated region lost its bitmap mapping");
            };
            let word_count = BitSlice::required_words(range.frame_count());

            // SAFETY: 비트맵은 검증을 통과한 페이지 정렬 주소에서 시작하며, 생성자의 호출자가
            // 메타데이터 프레임 전체를 연속된 쓰기 가능 메모리로 독점 제공한다. word_count개의
            // 워드는 메타데이터 프레임 안에 들어간다(BITS_PER_FRAME이 워드 크기의 배수다).
            // write_bytes는 기존 값을 읽지 않으므로 초기화되지 않은 메모리에도 쓸 수 있으며,
            // 0으로 채운 뒤에는 모든 워드가 유효한 usize이므로 슬라이스를 만들 수 있다.
            // 이 슬라이스는 이 반복 안에서만 쓰이며 다른 참조와 겹치지 않는다.
            let words = unsafe {
                bitmap.write_bytes(0, word_count);
                slice::from_raw_parts_mut(bitmap, word_count)
            };

            let marked = BitSlice::new(words, range.frame_count())
                .ok()
                .and_then(|mut bits| {
                    bits.fill_range(0..Self::metadata_frame_count(range), true)
                });
            if marked.is_none() {
                // 워드 수는 required_words로 맞췄고, 메타데이터 프레임 수는 위에서
                // 영역의 프레임 수보다 작음을 확인했다.
                unreachable!("bitmap buffer or metadata range does not fit its region");
            }
        }

        Ok(allocator)
    }

    /// 한 영역 안에서 4KiB 프레임 `count`개를 연속으로 할당하고 그 구간을 반환한다.
    ///
    /// 첫 프레임의 물리 프레임 번호는 `align`의 배수다. 구간 전체를 찾은 뒤에만 비트맵을 바꾼다.
    /// 반환하는 구간은 영역에서 [`PhysFrameRange::subrange`]로 잘라 낸다.
    fn allocate_frames(
        &mut self,
        count: usize,
        align: usize,
    ) -> Result<PhysFrameRange<Size4KiB>, FrameAllocError> {
        if count == 0 {
            return Err(FrameAllocError::EmptyRange);
        }

        for step in 0..self.region_count {
            let region_index = (self.next_region + step) % self.region_count;
            let hint = self.next_frame;
            let Some((range, mut bitmap)) = self.bitmap_mut(region_index) else {
                continue;
            };

            let start_idx = if step == 0 && hint < range.frame_count() {
                hint
            } else {
                0
            };
            let Some(start) =
                bitmap.find_run(false, count, align, Self::first_frame_number(range), start_idx)
            else {
                continue;
            };

            // find_run은 영역 안에 온전히 들어가는 구간만 반환한다.
            let end = start + count;
            let run = range
                .frame_at(start)
                .and_then(|first| range.subrange(first, count));
            let (Some(run), Some(())) = (run, bitmap.fill_range(start..end, true)) else {
                unreachable!("run returned by find_run lies outside its region");
            };

            self.next_region = region_index;
            self.next_frame = end;
            return Ok(run);
        }

        Err(FrameAllocError::OutOfFrames)
    }

    /// `start`부터 4KiB 프레임 `count`개를 빈 상태로 되돌린다.
    ///
    /// 구간 전체가 한 영역 안의 사용 중인 비메타데이터 프레임인지 확인한 뒤에만 비트맵을 바꾼다.
    ///
    /// # Safety
    ///
    /// 구간이 이 할당기의 현재 할당에 해당한다면 호출자가 그 할당을 소유해야 하며,
    /// 그 할당을 위해 만든 매핑과 CPU 및 장치의 접근을 모두 종료해야 한다.
    unsafe fn deallocate_frames(
        &mut self,
        start: PhysAddr,
        count: usize,
    ) -> Result<(), FrameAllocError> {
        if count == 0 {
            return Err(FrameAllocError::EmptyRange);
        }

        let region_index = self
            .regions
            .iter()
            .take(self.region_count)
            .position(|range| range.is_some_and(|range| range.index_of(start).is_some()))
            .ok_or(FrameAllocError::UnmanagedFrame)?;
        let (range, mut bitmap) = self
            .bitmap_mut(region_index)
            .ok_or(FrameAllocError::UnmanagedFrame)?;

        let first = range
            .index_of(start)
            .ok_or(FrameAllocError::UnmanagedFrame)?;
        let end = first
            .checked_add(count)
            .filter(|&end| end <= range.frame_count())
            .ok_or(FrameAllocError::UnmanagedFrame)?;

        if first < Self::metadata_frame_count(range) {
            return Err(FrameAllocError::MetadataFrame);
        }
        if bitmap.position(first..end, false).is_some() {
            return Err(FrameAllocError::AlreadyFree);
        }

        if bitmap.fill_range(first..end, false).is_none() {
            // end가 영역의 프레임 수, 즉 비트맵 길이 이하임을 위에서 확인했다.
            unreachable!("validated range exceeds its bitmap");
        }
        Ok(())
    }

    /// 영역의 앞쪽에서 비트맵이 차지하는 4KiB 프레임 수
    fn metadata_frame_count(range: PhysFrameRange<Size4KiB>) -> usize {
        range.frame_count().div_ceil(BITS_PER_FRAME)
    }

    /// 영역 첫 프레임의 물리 프레임 번호
    fn first_frame_number(range: PhysFrameRange<Size4KiB>) -> usize {
        // x86_64에서 usize와 u64의 크기가 같으므로 값이 잘리지 않는다.
        (range.start().start_address().as_raw() / Size4KiB::SIZE as u64) as usize
    }

    /// 영역의 비트맵이 시작하는 가상 주소
    fn bitmap_start(translation: &M, range: PhysFrameRange<Size4KiB>) -> Option<*mut usize> {
        let start = translation.to_virt(range.start().start_address())?;
        Some(ptr::with_exposed_provenance_mut::<usize>(start.into()))
    }

    /// 영역의 비트맵 프레임이 `translation`으로 연속된 정렬 가상 주소에 대응하는지 확인한다.
    fn validate_bitmap_mapping(
        translation: &M,
        range: PhysFrameRange<Size4KiB>,
    ) -> Result<(), FrameAllocInitError> {
        let error = FrameAllocInitError::InvalidMetadataMapping;
        let start = translation
            .to_virt(range.start().start_address())
            .ok_or(error)?
            .as_u64();
        // 메타데이터 프레임은 1개 이상이므로 reserved_bytes는 0이 아니다.
        let reserved_bytes = Self::metadata_frame_count(range) as u64 * Size4KiB::SIZE as u64;
        let expected_last = start.checked_add(reserved_bytes - 1).ok_or(error)?;
        let last_physical = range.address_at(reserved_bytes - 1).ok_or(error)?;
        let last_virtual = translation.to_virt(last_physical).ok_or(error)?;

        if start == 0
            || !start.is_multiple_of(Size4KiB::SIZE as u64)
            || last_virtual.as_u64() != expected_last
            || start >> VirtAddr::SIGN_BIT != expected_last >> VirtAddr::SIGN_BIT
        {
            return Err(error);
        }

        Ok(())
    }

    /// 영역과 그 비트맵을 빌린다.
    fn bitmap_mut(
        &mut self,
        region_index: usize,
    ) -> Option<(PhysFrameRange<Size4KiB>, BitSlice<'_>)> {
        let range = (*self.regions.get(region_index)?)?;
        let bitmap = Self::bitmap_start(self.translation, range)?;
        let word_count = BitSlice::required_words(range.frame_count());

        // SAFETY: regions에는 주소가 검증되고 비트맵 워드가 모두 초기화된 영역만 들어 있다.
        // usize 정렬을 만족하는 비트맵 전체는 메타데이터 프레임 안의 쓰기 가능한 연속
        // 메모리로 매핑되어 있으며, 크기는 영역의 32768분의 1 수준이므로 isize::MAX 이하다.
        // 생성자의 독점 사용 조건과 self의 가변 대여가 슬라이스 수명 동안 중복 접근을 막는다.
        let words = unsafe { slice::from_raw_parts_mut(bitmap, word_count) };
        let Ok(bits) = BitSlice::new(words, range.frame_count()) else {
            // 워드 수를 required_words로 맞췄으므로 버퍼가 부족할 수 없다.
            unreachable!("bitmap buffer is smaller than its region");
        };
        Some((range, bits))
    }
}

/// 페이지 크기 `S`의 프레임 하나가 차지하는 4KiB 프레임 수
///
/// `S`의 크기가 4KiB의 배수가 아니면 컴파일 시점에 오류가 난다.
const fn frames_per_page<S: PageSize>() -> usize {
    const {
        assert!(S::SIZE >= Size4KiB::SIZE && S::SIZE.is_multiple_of(Size4KiB::SIZE));
    }
    S::SIZE / Size4KiB::SIZE
}

impl<S, M> FrameAllocator<S> for FrameAlloc<'_, M>
where
    S: PageSize,
    M: PhysToVirt<Phys = PhysAddr, Virt = VirtAddr>,
{
    type Frame = PhysFrame<S>;
    type Error = FrameAllocError;

    fn allocate(&mut self) -> Result<Self::Frame, Self::Error> {
        let per_page = frames_per_page::<S>();
        let run = self.allocate_frames(per_page, per_page)?;
        let Some(frame) = PhysFrame::from_start_address(run.start().start_address()) else {
            // 첫 프레임의 물리 프레임 번호가 per_page의 배수이므로 주소는 S::SIZE에 정렬된다.
            unreachable!("allocated frame is not aligned to its page size");
        };
        Ok(frame)
    }
}

impl<S, M> FrameReclaimer<S> for FrameAlloc<'_, M>
where
    S: PageSize,
    M: PhysToVirt<Phys = PhysAddr, Virt = VirtAddr>,
{
    /// # Safety
    ///
    /// [`FrameReclaimer::deallocate`]의 호출 조건을 만족해야 한다.
    unsafe fn deallocate(&mut self, frame: Self::Frame) -> Result<(), Self::Error> {
        // SAFETY: 이 함수의 호출 조건이 deallocate_frames의 호출 조건과 같다.
        unsafe { self.deallocate_frames(frame.start_address(), frames_per_page::<S>()) }
    }
}

impl<S, M> FrameRangeAllocator<S> for FrameAlloc<'_, M>
where
    S: PageSize,
    M: PhysToVirt<Phys = PhysAddr, Virt = VirtAddr>,
{
    type FrameRange = PhysFrameRange<S>;

    fn allocate_range(&mut self, count: usize) -> Result<Self::FrameRange, Self::Error> {
        if count == 0 {
            return Err(FrameAllocError::EmptyRange);
        }

        let per_page = frames_per_page::<S>();
        let frame_count = count
            .checked_mul(per_page)
            .ok_or(FrameAllocError::OutOfFrames)?;
        let run = self.allocate_frames(frame_count, per_page)?;

        let range = PhysFrame::from_start_address(run.start().start_address())
            .and_then(|start| run.subrange(start, count));
        let Some(range) = range else {
            // 첫 프레임은 S::SIZE에 정렬되어 있고, S 프레임 count개는 할당한 4KiB 구간과
            // 정확히 같은 영역을 차지한다.
            unreachable!("allocated run does not form a valid frame range");
        };
        Ok(range)
    }
}

impl<S, M> FrameRangeReclaimer<S> for FrameAlloc<'_, M>
where
    S: PageSize,
    M: PhysToVirt<Phys = PhysAddr, Virt = VirtAddr>,
{
    /// # Safety
    ///
    /// [`FrameRangeReclaimer::deallocate_range`]의 호출 조건을 만족해야 한다.
    unsafe fn deallocate_range(&mut self, range: Self::FrameRange) -> Result<(), Self::Error> {
        let frame_count = range
            .frame_count()
            .checked_mul(frames_per_page::<S>())
            .ok_or(FrameAllocError::UnmanagedFrame)?;

        // SAFETY: 이 함수의 호출 조건이 deallocate_frames의 호출 조건과 같다.
        unsafe { self.deallocate_frames(range.start().start_address(), frame_count) }
    }
}
