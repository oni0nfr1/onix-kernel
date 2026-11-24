use super::address::PhysAddr;

/// 4KiB 물리 프레임의 시작 주소입니다.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct PhysFrame(PhysAddr);

impl PhysFrame {
    pub const SIZE: u64 = 4096;

    pub fn from_start_address(address: PhysAddr) -> Option<Self> {
        address
            .as_u64()
            .is_multiple_of(Self::SIZE)
            .then_some(Self(address))
    }

    pub fn start_address(self) -> PhysAddr {
        self.0
    }
}

/// 시작 프레임을 포함하고 끝 주소를 제외하는 연속 물리 프레임 범위입니다.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PhysFrameRange {
    start: PhysFrame,
    last_address: PhysAddr,
}

impl PhysFrameRange {
    pub fn from_start_and_len(start: u64, byte_len: u64) -> Option<Self> {
        if byte_len == 0 || !byte_len.is_multiple_of(PhysFrame::SIZE) {
            return None;
        }

        let end_exclusive = start.checked_add(byte_len)?;
        let last_address = PhysAddr::new(end_exclusive - 1)?;
        let start = PhysFrame::from_start_address(last_address.address_at_or_below(start)?)?;
        Some(Self {
            start,
            last_address,
        })
    }

    pub fn start(self) -> PhysFrame {
        self.start
    }

    pub fn end_exclusive(self) -> u64 {
        self.last_address.as_u64() + 1
    }

    pub(super) fn frame_count(self) -> usize {
        ((self.end_exclusive() - self.start.0.as_u64()) / PhysFrame::SIZE) as usize
    }

    pub(super) fn frame_at(self, index: usize) -> Option<PhysFrame> {
        let offset = (index as u64).checked_mul(PhysFrame::SIZE)?;
        PhysFrame::from_start_address(self.address_at(offset)?)
    }

    pub(super) fn address_at(self, byte_offset: u64) -> Option<PhysAddr> {
        let address = self.start.0.as_u64().checked_add(byte_offset)?;
        self.last_address.address_at_or_below(address)
    }
}
