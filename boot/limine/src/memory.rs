use limine_protocol::{
    memmap::MEMMAP_USABLE,
    paging::PagingMode,
    request::{HhdmRequest, MemmapRequest, PagingModeRequest},
};

#[used]
#[unsafe(link_section = ".limine_requests")]
static HHDM_REQUEST: HhdmRequest = HhdmRequest::new();

#[used]
#[unsafe(link_section = ".limine_requests")]
static MEMMAP_REQUEST: MemmapRequest = MemmapRequest::new();

#[used]
#[unsafe(link_section = ".limine_requests")]
static PAGING_MODE_REQUEST: PagingModeRequest = PagingModeRequest::new_exact(PagingMode::MIN);

/// Limine이 설정한 초기 HHDM의 주소 변환기입니다.
///
/// 복제는 명시적으로 한다. 커널이 자체 직접 매핑으로 주소 공간을 바꿀 때 이 값을 들고 있는 곳을 찾을 수 있게
/// `Copy`는 구현하지 않는다.
#[derive(Clone)]
pub struct Hhdm {
    offset: u64,
}

impl Hhdm {
    pub fn from_request() -> Option<Self> {
        Some(Self {
            offset: HHDM_REQUEST.response()?.offset,
        })
    }

    /// 물리 주소 값에 오프셋을 적용해 HHDM 가상 주소 값을 구합니다.
    pub fn phys_to_virt(&self, physical_address: u64) -> Option<u64> {
        self.offset.checked_add(physical_address)
    }

    /// HHDM에서 얻은 가상 주소 값에 오프셋을 역적용합니다.
    pub fn virt_to_phys(&self, virtual_address: u64) -> Option<u64> {
        virtual_address.checked_sub(self.offset)
    }
}

/// 메모리 맵의 `USABLE` 영역을 물리 시작 주소와 바이트 길이로 반환합니다.
pub fn usable_ranges() -> Option<impl Iterator<Item = (u64, u64)>> {
    let response = MEMMAP_REQUEST.response()?;
    Some(
        response
            .entries()
            .iter()
            .filter(|entry| entry.type_ == MEMMAP_USABLE)
            .map(|entry| (entry.base, entry.length)),
    )
}

/// 현재 페이징 모드가 이 아키텍처의 최소 모드인지 확인합니다.
pub fn uses_minimum_paging_mode() -> Option<bool> {
    Some(PAGING_MODE_REQUEST.response()?.mode == PagingMode::MIN)
}
