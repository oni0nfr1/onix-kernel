use core::{ptr, slice};

use kernel_memory::frame::{FrameAllocator, FrameReclaimer};

use super::{
    address::{PhysToVirt, VirtAddr},
    frame::{PhysFrame, PhysFrameRange},
};

const MAX_REGIONS: usize = 128;
const BITS_PER_WORD: usize = u64::BITS as usize;
const BITS_PER_FRAME: usize = PhysFrame::SIZE as usize * u8::BITS as usize;

/// 관리 영역 목록을 보관하고 각 영역의 앞쪽 프레임에 비트맵을 두는 할당기입니다.
pub struct FrameAlloc<'map, M: PhysToVirt> {
    regions: [Option<PhysFrameRange>; MAX_REGIONS],
    region_count: usize,
    translation: &'map M,
    next_region: usize,
    next_word: usize,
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
    OutOfFrames,
    UnmanagedFrame,
    MetadataFrame,
    AlreadyFree,
}

impl<'map, M: PhysToVirt> FrameAlloc<'map, M> {
    /// 입력 범위를 주소 순서로 받아 최대 128개 영역 앞쪽에 비트맵을 초기화합니다.
    /// 비트맵만으로 가득 차는 영역은 건너뛰고, 모든 입력을 검증한 후 비트맵을 씁니다.
    ///
    /// # Safety
    ///
    /// 입력 범위는 할당기에 독점적으로 맡길 수 있는 사용 가능한 RAM이어야 합니다.
    /// 반환한 프레임만 해당 할당의 소유자가 사용하고, 비트맵은 할당기만 접근해야 합니다.
    /// 비트맵에 쓰는 각 영역의 앞부분은 `translation`이 돌려주는 가상 주소에 연속으로
    /// 매핑되어야 합니다. 할당기를 사용하는 동안 같은 물리 주소는 같은 가상 주소로
    /// 변환되어야 하며, 그 가상 주소에서 같은 RAM을 읽고 쓸 수 있어야 합니다.
    pub unsafe fn new(
        spaces: impl IntoIterator<Item = PhysFrameRange>,
        translation: &'map M,
    ) -> Result<Self, FrameAllocInitError> {
        let mut allocator = Self {
            regions: [None; MAX_REGIONS],
            region_count: 0,
            translation,
            next_region: 0,
            next_word: 0,
        };
        let mut previous_end = 0;
        for range in spaces {
            if range.start().start_address().as_u64() < previous_end {
                return Err(FrameAllocInitError::UnorderedOrOverlappingRanges);
            }
            previous_end = range.end_exclusive();

            if Self::bitmap_frame_count(range) >= range.frame_count() {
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
            let word_count = range.frame_count().div_ceil(BITS_PER_WORD);
            let reserved_frames = Self::bitmap_frame_count(range);
            let start = Self::bitmap_virtual_start(translation, range)
                .ok_or(FrameAllocInitError::InvalidMetadataMapping)?;
            let bitmap = ptr::with_exposed_provenance_mut::<u64>(start.as_u64() as usize);

            for word_index in 0..word_count {
                let first_bit = word_index * BITS_PER_WORD;
                let reserved_bits = reserved_frames.saturating_sub(first_bit).min(BITS_PER_WORD);
                let valid_bits = range
                    .frame_count()
                    .saturating_sub(first_bit)
                    .min(BITS_PER_WORD);
                let reserved_mask = u64::MAX
                    .checked_shr((BITS_PER_WORD - reserved_bits) as u32)
                    .unwrap_or(0);
                let tail_mask = u64::MAX.checked_shl(valid_bits as u32).unwrap_or(0);

                // SAFETY: 이 범위의 비트맵은 검증을 통과한 정렬 주소에서 시작한다.
                // 생성자의 호출자가 예약한 프레임을 연속된 쓰기 가능 메모리로 독점 제공한다.
                // word_index는 그 프레임 안의 비트맵 길이보다 작으며 write는 기존 값을 읽지 않는다.
                unsafe { bitmap.add(word_index).write(reserved_mask | tail_mask) };
            }
        }

        Ok(allocator)
    }

    fn bitmap_frame_count(range: PhysFrameRange) -> usize {
        range.frame_count().div_ceil(BITS_PER_FRAME)
    }

    fn validate_bitmap_mapping(
        translation: &M,
        range: PhysFrameRange,
    ) -> Result<(), FrameAllocInitError> {
        let error = FrameAllocInitError::InvalidMetadataMapping;
        let start = Self::bitmap_virtual_start(translation, range)
            .ok_or(error)?
            .as_u64();
        let reserved_bytes = Self::bitmap_frame_count(range) as u64 * PhysFrame::SIZE;
        let expected_last = start.checked_add(reserved_bytes).ok_or(error)? - 1;
        let last_physical = range.address_at(reserved_bytes - 1).ok_or(error)?;
        let last_virtual = translation.phys_to_virt(last_physical).ok_or(error)?;

        if start == 0
            || !start.is_multiple_of(PhysFrame::SIZE)
            || last_virtual.as_u64() != expected_last
            || start >> VirtAddr::SIGN_BIT != expected_last >> VirtAddr::SIGN_BIT
        {
            return Err(error);
        }

        Ok(())
    }

    fn bitmap_virtual_start(translation: &M, range: PhysFrameRange) -> Option<VirtAddr> {
        translation.phys_to_virt(range.start().start_address())
    }

    fn bitmap_mut(&mut self, region_index: usize) -> Option<(PhysFrameRange, &mut [u64])> {
        let range = (*self.regions.get(region_index)?)?;
        let word_count = range.frame_count().div_ceil(BITS_PER_WORD);
        let start = Self::bitmap_virtual_start(self.translation, range)?;
        let bitmap = ptr::with_exposed_provenance_mut::<u64>(start.as_u64() as usize);

        // SAFETY: regions에는 주소가 검증되고 비트맵 워드가 모두 초기화된 영역만 들어 있다.
        // u64 정렬을 만족하는 비트맵 전체는 쓰기 가능한 연속 메모리로 매핑되어 있고,
        // 크기는 물리 범위의 32768분의 1을 u64 단위로 올린 값이므로 isize::MAX 이하다.
        // 생성자의 독점 사용 조건과 self의 가변 대여가 슬라이스 수명 동안 중복 접근을 막는다.
        let bitmap = unsafe { slice::from_raw_parts_mut(bitmap, word_count) };
        Some((range, bitmap))
    }
}

impl<M: PhysToVirt> FrameAllocator for FrameAlloc<'_, M> {
    type Frame = PhysFrame;
    type Error = FrameAllocError;

    fn allocate(&mut self) -> Result<Self::Frame, Self::Error> {
        for step in 0..self.region_count {
            let region_index = (self.next_region + step) % self.region_count;
            let first_word = if step == 0 { self.next_word } else { 0 };
            let Some((range, bitmap)) = self.bitmap_mut(region_index) else {
                continue;
            };

            // first_word는 0이거나 이 영역에서 마지막으로 할당한 워드의 인덱스다.
            let (before, after) = bitmap.split_at_mut(first_word);
            let words = (first_word..).zip(after).chain((0..).zip(before));
            for (word_index, word) in words {
                let free_bits = !*word;
                if free_bits == 0 {
                    continue;
                }

                let bit = free_bits.trailing_zeros();
                let frame_index = word_index * BITS_PER_WORD + bit as usize;
                let Some(frame) = range.frame_at(frame_index) else {
                    continue;
                };

                *word |= 1 << bit;
                self.next_region = region_index;
                self.next_word = word_index;
                return Ok(frame);
            }
        }

        Err(FrameAllocError::OutOfFrames)
    }
}

impl<M: PhysToVirt> FrameReclaimer for FrameAlloc<'_, M> {
    /// # Safety
    ///
    /// [`FrameReclaimer::deallocate`]의 호출 조건을 만족해야 합니다.
    unsafe fn deallocate(&mut self, frame: Self::Frame) -> Result<(), Self::Error> {
        let address = frame.start_address().as_u64();
        let region_index = self
            .regions
            .iter()
            .position(|range| {
                range.is_some_and(|range| range.start() <= frame && address < range.end_exclusive())
            })
            .ok_or(FrameAllocError::UnmanagedFrame)?;
        let (range, bitmap) = self
            .bitmap_mut(region_index)
            .ok_or(FrameAllocError::UnmanagedFrame)?;
        let frame_index =
            ((address - range.start().start_address().as_u64()) / PhysFrame::SIZE) as usize;
        if frame_index < Self::bitmap_frame_count(range) {
            return Err(FrameAllocError::MetadataFrame);
        }

        let word = bitmap
            .get_mut(frame_index / BITS_PER_WORD)
            .ok_or(FrameAllocError::UnmanagedFrame)?;
        let mask = 1 << (frame_index % BITS_PER_WORD);
        if *word & mask == 0 {
            return Err(FrameAllocError::AlreadyFree);
        }

        *word &= !mask;
        Ok(())
    }
}
