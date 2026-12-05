use core::ops::Range;

pub struct BitSlice<'a> {
    buf: &'a mut [usize],
    size: usize,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum BitmapInitError {
    BufferTooSmall,
}

impl<'a> BitSlice<'a> {
    const BITS_IN_WORD: usize = usize::BITS as usize;

    pub const fn required_words(size: usize) -> usize {
        size.div_ceil(Self::BITS_IN_WORD)
    }

    pub fn new(buf: &'a mut [usize], size: usize) -> Result<Self, BitmapInitError> {
        let word_count = Self::required_words(size);
        if buf.len() < word_count {
            return Err(BitmapInitError::BufferTooSmall);
        }

        Ok(Self { buf: &mut buf[0..word_count], size })
    }

    pub fn fill(&mut self, value: bool) {
        self.buf.fill(if value { usize::MAX } else { 0 });
    }

    pub fn get(&self, idx: usize) -> Option<bool> {
        if idx >= self.size {
            return None;
        }

        let (word_offset, bit_offset) = Self::locate(idx);

        let word = self.buf[word_offset];
        let mask = 1 << bit_offset;

        Some(word & mask != 0)
    }

    pub fn try_set(&mut self, idx: usize, value: bool) -> Option<()> {
        if idx >= self.size {
            return None;
        }

        let (word_offset, bit_offset) = Self::locate(idx);

        let word = &mut self.buf[word_offset];
        let mask = 1 << bit_offset;

        if value {
            *word |= mask;
        } else {
            *word &= !mask;
        }

        Some(())
    }

    /// `idx` 위치의 비트를 `value`로 설정한다.
    ///
    /// # Panics
    /// `idx`가 비트 슬라이스 길이 이상이면 패닉한다. 패닉 없이 처리하려면
    /// [`BitSlice::try_set`]을 사용한다.
    pub fn set(&mut self, idx: usize, value: bool) {
        self.try_set(idx, value).unwrap();
    }

    pub fn try_toggle(&mut self, idx: usize) -> Option<()> {
        if idx >= self.size {
            return None;
        }

        let (word_offset, bit_offset) = Self::locate(idx);

        let word = &mut self.buf[word_offset];
        let mask = 1 << bit_offset;

        *word ^= mask;

        Some(())
    }

    /// `idx` 위치의 비트를 반전한다.
    ///
    /// # Panics
    /// `idx`가 비트 슬라이스 길이 이상이면 패닉한다. 패닉 없이 처리하려면
    /// [`BitSlice::try_toggle`]을 사용한다.
    pub fn toggle(&mut self, idx: usize) {
        self.try_toggle(idx).unwrap();
    }

    /// `value`가 연속으로 `size`개 있는 구간의 시작 인덱스를 찾는다.
    /// 시작 후보는 `start_idx`부터 끝까지 살핀 뒤 인덱스 0부터 `start_idx` 전까지 살핀다.
    /// 반환하는 구간은 비트 슬라이스의 끝을 넘지 않는다.
    /// 시작 인덱스에 `offset`을 더한 위치는 `align`의 배수여야 한다.
    /// 길이나 정렬이 0이거나 시작 인덱스가 범위 밖이거나 구간이 없으면 `None`을 반환한다.
    pub fn find_run(
        &self,
        value: bool,
        size: usize,
        align: usize,
        offset: usize,
        start_idx: usize,
    ) -> Option<usize> {
        if size == 0 || align == 0 || start_idx >= self.size {
            return None;
        }

        // 구간이 슬라이스 끝을 넘지 않는 시작 인덱스의 상한(미포함)
        let start_limit = self.size.checked_sub(size)? + 1;
        // (start + offset) % align == 0 을 만족하는 start의 나머지
        let remainder = (align - offset % align) % align;
        let run = RunQuery {
            value,
            size,
            align,
            remainder,
        };

        self.find_run_in(start_idx..start_limit, run)
            .or_else(|| self.find_run_in(0..start_idx.min(start_limit), run))
    }

    /// 시작 인덱스가 `starts`에 속하는 구간 중 가장 앞의 것을 찾는다.
    /// `starts.end`는 `self.size - run.size + 1` 이하여야 한다.
    fn find_run_in(&self, starts: Range<usize>, run: RunQuery) -> Option<usize> {
        let mut start = starts.start;
        loop {
            start = run.align_up(start)?;
            if start >= starts.end {
                return None;
            }

            // starts.end의 조건에 따라 start + run.size는 self.size를 넘지 않는다.
            let Some(mismatch) = self.position(start..start + run.size, !run.value) else {
                return Some(start);
            };

            // mismatch부터 이어지는 다른 값의 비트에서는 구간이 시작될 수 없으므로
            // 그 뒤에 처음 나오는 `run.value` 비트를 다음 후보로 삼는다.
            start = self.position(mismatch..starts.end, run.value)?;
        }
    }

    /// `range` 안의 비트를 모두 `value`로 설정한다.
    /// `range`가 비어 있지 않고 `range.end`가 비트 슬라이스 길이를 넘으면 아무것도 바꾸지 않고 `None`을 반환한다.
    pub fn fill_range(&mut self, range: Range<usize>, value: bool) -> Option<()> {
        if range.start < range.end && range.end > self.size {
            return None;
        }

        let mut index = range.start;
        while index < range.end {
            let (word_offset, bit_offset) = Self::locate(index);
            let span = (Self::BITS_IN_WORD - bit_offset).min(range.end - index);
            // span은 1 이상 BITS_IN_WORD 이하이므로 시프트 양은 워드 크기보다 작다.
            let mask = (usize::MAX >> (Self::BITS_IN_WORD - span)) << bit_offset;

            // index < range.end <= self.size이므로 word_offset은 buf 범위 안이다.
            let word = &mut self.buf[word_offset];
            if value {
                *word |= mask;
            } else {
                *word &= !mask;
            }
            index += span;
        }

        Some(())
    }

    /// `range` 안에서 `value`인 첫 비트의 인덱스를 찾는다.
    /// 비트 슬라이스 길이 이상의 인덱스는 살피지 않는다.
    pub fn position(&self, range: Range<usize>, value: bool) -> Option<usize> {
        let end = range.end.min(self.size);
        let mut index = range.start;
        while index < end {
            let (word_offset, bit_offset) = Self::locate(index);
            // index < self.size이고 buf는 size 비트를 담는 워드 수만큼이므로 범위 안이다.
            let word = self.buf[word_offset];
            let hits = (if value { word } else { !word }) >> bit_offset;
            let span = (Self::BITS_IN_WORD - bit_offset).min(end - index);

            // 시프트로 채워진 상위 비트는 0이므로 일치로 세지 않는다.
            let found = hits.trailing_zeros() as usize;
            if found < span {
                return Some(index + found);
            }
            index += span;
        }

        None
    }

    /// 비트 인덱스를 워드 인덱스와 워드 안의 비트 위치로 나눈다.
    const fn locate(idx: usize) -> (usize, usize) {
        (idx / Self::BITS_IN_WORD, idx % Self::BITS_IN_WORD)
    }
}

/// `find_run`이 찾는 구간의 조건이다.
#[derive(Clone, Copy)]
struct RunQuery {
    value: bool,
    size: usize,
    align: usize,
    /// 시작 인덱스를 `align`으로 나눈 나머지
    remainder: usize,
}

impl RunQuery {
    /// `index` 이상이면서 `align`으로 나눈 나머지가 `remainder`인 가장 작은 인덱스를 구한다.
    fn align_up(self, index: usize) -> Option<usize> {
        let current = index % self.align;
        let distance = if current <= self.remainder {
            self.remainder - current
        } else {
            self.align - (current - self.remainder)
        };
        index.checked_add(distance)
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use std::prelude::rust_2024::*;
    use super::*;

    #[test]
    fn create_bitmap() {
        let mut buffer = Box::new([0usize; BitSlice::required_words(100)]);

        BitSlice::new(buffer.as_mut_slice(), 100).unwrap();
    }

    #[test]
    fn bitmap_writing() {
        let mut buffer = Box::new([0usize; BitSlice::required_words(100)]);

        let mut bitmap = BitSlice::new(buffer.as_mut_slice(), 100).unwrap();

        assert_eq!(bitmap.get(50), Some(false));
        bitmap.set(50, true);
        assert_eq!(bitmap.get(50), Some(true));

        assert_eq!(bitmap.get(99), Some(false));
        bitmap.set(99, true);
        assert_eq!(bitmap.get(99), Some(true));
    }

    #[test]
    fn find_run_across_words() {
        let boundary = usize::BITS as usize;
        let mut buffer = [0; 2];
        let mut bits = BitSlice::new(&mut buffer, boundary + 8).unwrap();

        for value in [false, true] {
            bits.fill(!value);
            for index in boundary - 3..boundary + 4 {
                bits.set(index, value);
            }

            assert_eq!(bits.find_run(value, 7, 1, 0, 0), Some(boundary - 3));
            assert_eq!(
                bits.find_run(value, 7, 1, 0, boundary - 2),
                Some(boundary - 3)
            );
        }
    }

    #[test]
    fn find_run_with_alignment_and_offset() {
        let mut buffer = [0; 1];
        let mut bits = BitSlice::new(&mut buffer, 20).unwrap();
        bits.set(4, true);

        assert_eq!(bits.find_run(false, 4, 5, 2, 0), Some(8));
        assert_eq!(bits.find_run(false, 4, 5, 2, 9), Some(13));
        assert_eq!(bits.find_run(false, 4, 5, 2, 19), Some(8));
        assert_eq!(bits.find_run(false, 1, 2, usize::MAX, 1), Some(1));
    }

    #[test]
    fn find_run_stays_within_the_bit_slice() {
        let boundary = usize::BITS as usize;
        let mut buffer = [usize::MAX; 2];
        let mut bits = BitSlice::new(&mut buffer, boundary + 2).unwrap();

        assert_eq!(bits.find_run(true, 2, 1, 0, boundary), Some(boundary));
        assert_eq!(bits.find_run(true, 3, 1, 0, boundary), Some(0));
        assert_eq!(bits.find_run(true, boundary + 3, 1, 0, 0), None);
        assert_eq!(bits.find_run(true, 0, 1, 0, 0), None);
        assert_eq!(bits.find_run(true, 1, 0, 0, 0), None);
        assert_eq!(bits.find_run(true, 1, 1, 0, boundary + 2), None);
        assert_eq!(bits.find_run(true, 1, 2, 0, usize::MAX), None);

        bits.fill(false);
        bits.set(0, true);
        bits.set(boundary + 1, true);
        assert_eq!(bits.find_run(true, 2, 1, 0, boundary + 1), None);
    }

    #[test]
    fn find_run_skips_mismatches_spanning_words() {
        let word = usize::BITS as usize;
        let mut buffer = [0; 4];
        let mut bits = BitSlice::new(&mut buffer, word * 4).unwrap();

        // 첫 비트만 비어 있고 세 워드에 걸쳐 채워진 뒤에 빈 구간이 이어진다.
        bits.fill(true);
        for index in [0].into_iter().chain(word * 3 + 5..word * 4) {
            bits.set(index, false);
        }

        assert_eq!(bits.find_run(false, 4, 1, 0, 0), Some(word * 3 + 5));
        assert_eq!(bits.find_run(false, 4, 4, 0, 0), Some(word * 3 + 8));
        assert_eq!(bits.find_run(false, 1, 1, 0, 1), Some(word * 3 + 5));
        assert_eq!(bits.find_run(false, 1, 1, 0, word * 3 + 6), Some(word * 3 + 6));
        assert_eq!(bits.find_run(false, word, 1, 0, 0), None);
    }

    #[test]
    fn find_run_wraps_to_earlier_starts() {
        let mut buffer = [0; 1];
        let mut bits = BitSlice::new(&mut buffer, 16).unwrap();
        bits.fill(true);
        for index in 2..6 {
            bits.set(index, false);
        }

        // start_idx 이후에는 없으므로 앞쪽 후보에서 찾는다.
        assert_eq!(bits.find_run(false, 3, 1, 0, 8), Some(2));
        // start_idx 앞에서 시작해 start_idx를 넘어가는 구간도 찾는다.
        assert_eq!(bits.find_run(false, 4, 1, 0, 3), Some(2));
        assert_eq!(bits.find_run(false, 5, 1, 0, 0), None);
    }

    #[test]
    fn fill_range_across_words() {
        let word = usize::BITS as usize;
        let mut buffer = [0; 3];
        let mut bits = BitSlice::new(&mut buffer, word * 2 + 10).unwrap();

        assert_eq!(bits.fill_range(word - 3..word * 2 + 4, true), Some(()));
        for index in 0..word * 2 + 10 {
            let expected = (word - 3..word * 2 + 4).contains(&index);
            assert_eq!(bits.get(index), Some(expected), "index {index}");
        }

        assert_eq!(bits.fill_range(word - 1..word + 1, false), Some(()));
        assert_eq!(bits.position(word - 3..word * 2, false), Some(word - 1));
        assert_eq!(bits.position(word + 1..word * 2 + 4, false), None);

        // 범위를 넘으면 아무것도 바꾸지 않는다.
        assert_eq!(bits.fill_range(0..word * 2 + 11, true), None);
        assert_eq!(bits.get(0), Some(false));
        // 빈 범위는 위치와 무관하게 성공한다.
        assert_eq!(bits.fill_range(usize::MAX..usize::MAX, true), Some(()));
    }

    #[test]
    #[cfg(target_pointer_width = "64")]
    fn bitmap_out_of_bounds_64bit() {
        let mut buffer = vec![0b0011001100110011001100110011001100110011001100110011001100110011];

        let mut bitmap = BitSlice::new(buffer.as_mut_slice(), 64).unwrap();

        assert_eq!(bitmap.get(63), Some(false));
        assert_eq!(bitmap.try_set(63, true), Some(()));
        assert_eq!(bitmap.get(63), Some(true));
        assert_eq!(bitmap.get(64), None);
    }

    #[test]
    #[cfg(target_pointer_width = "32")]
    fn bitmap_out_of_bounds_32bit() {
        let mut buffer = vec![0b00110011001100110011001100110011];

        let mut bitmap = BitSlice::new(buffer.as_mut_slice(), 32).unwrap();

        assert_eq!(bitmap.get(31), Some(false));
        assert_eq!(bitmap.try_set(31, true), Some(()));
        assert_eq!(bitmap.get(31), Some(true));
        assert_eq!(bitmap.get(32), None);
    }
}
