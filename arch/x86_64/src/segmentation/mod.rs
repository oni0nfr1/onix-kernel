//! x86-64 GDT와 TSS의 준비, 그리고 현재 CPU의 세그먼트 레지스터 갱신.

use core::{
    arch::asm,
    marker::PhantomPinned,
    mem::{offset_of, size_of},
    pin::Pin,
    sync::atomic::{AtomicBool, Ordering},
};

use kernel_privilege::KernelPrivilege;

const MAX_GDT_ENTRIES: usize = 1 << 13;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrivilegeLevel {
    Ring0,
    Ring1,
    Ring2,
    Ring3,
}

#[derive(Clone, Copy)]
pub struct Code64Descriptor {
    privilege: PrivilegeLevel,
}

impl Code64Descriptor {
    pub const fn new(privilege: PrivilegeLevel) -> Self {
        Self { privilege }
    }

    fn encode(self) -> u64 {
        // Present, execute/read, accessed, L=1, D=0.
        0x00af_9b00_0000_ffff | ((self.privilege as u64) << 45)
    }
}

#[derive(Clone, Copy)]
pub struct DataDescriptor {
    privilege: PrivilegeLevel,
}

impl DataDescriptor {
    pub const fn new(privilege: PrivilegeLevel) -> Self {
        Self { privilege }
    }

    fn encode(self) -> u64 {
        // Present, read/write, accessed, L=0, B=1.
        0x00cf_9300_0000_ffff | ((self.privilege as u64) << 45)
    }
}

#[derive(Clone, Copy)]
pub enum SegmentDescriptor {
    Null,
    Code64(Code64Descriptor),
    Data(DataDescriptor),
    /// 저장소 안의 TSS를 가리킨다. 배열의 다음 항목은 `Null`이어야 한다.
    Tss,
}

/// GDT 엔트리를 지정하는 커널용 선택자.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SegmentSelector(u16);

impl SegmentSelector {
    /// GDT 인덱스가 `1..=8191`에 들면 RPL 0 선택자를 만든다.
    pub const fn kernel_gdt(index: usize) -> Option<Self> {
        if index == 0 || index >= MAX_GDT_ENTRIES {
            return None;
        }
        Some(Self::encode_kernel_gdt(index))
    }

    const fn encode_kernel_gdt(index: usize) -> Self {
        Self((index as u16) << 3)
    }

    pub(crate) const fn as_raw(self) -> u16 {
        self.0
    }
}

/// TSS에 기록할 스택 상단의 가상 주소.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StackTop(u64);

impl StackTop {
    /// 4단계 페이징의 정규 주소인지, 16바이트 정렬인지 검사한다.
    /// 주소의 매핑 여부와 수명은 호출자가 관리한다.
    pub const fn new(address: u64) -> Result<Self, SegmentationError> {
        let canonical = (((address << 16) as i64) >> 16) as u64;
        if address != canonical || address & 0xf != 0 {
            return Err(SegmentationError::InvalidStackTop);
        }
        Ok(Self(address))
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct TaskStateSegment {
    reserved0: u32,
    rsp: [[u8; 8]; 3],
    reserved1: [u8; 8],
    ist: [[u8; 8]; 7],
    reserved2: [u8; 8],
    reserved3: u16,
    io_map_base: u16,
}

const _: () = {
    assert!(size_of::<TaskStateSegment>() == 104);
    assert!(offset_of!(TaskStateSegment, rsp) == 4);
    assert!(offset_of!(TaskStateSegment, ist) == 36);
    assert!(offset_of!(TaskStateSegment, io_map_base) == 102);
};

impl TaskStateSegment {
    /// 스택 슬롯을 비우고 I/O 비트맵 없이 TSS를 초기화한다.
    pub const fn new() -> Self {
        Self {
            reserved0: 0,
            rsp: [[0; 8]; 3],
            reserved1: [0; 8],
            ist: [[0; 8]; 7],
            reserved2: [0; 8],
            reserved3: 0,
            io_map_base: size_of::<Self>() as u16,
        }
    }

    /// RSP0부터 RSP2까지 모두 갱신한다. `None`은 0으로 기록한다.
    pub const fn set_rsp(&mut self, tops: [Option<StackTop>; 3]) {
        Self::set_stack_tops(&mut self.rsp, tops);
    }

    /// IST1부터 IST7까지 모두 갱신한다. `None`은 0으로 기록한다.
    pub const fn set_ist(&mut self, tops: [Option<StackTop>; 7]) {
        Self::set_stack_tops(&mut self.ist, tops);
    }

    const fn set_stack_tops<const N: usize>(slots: &mut [[u8; 8]; N], tops: [Option<StackTop>; N]) {
        let mut i = 0;
        while i < N {
            slots[i] = match tops[i] {
                Some(top) => top.0.to_le_bytes(),
                None => [0; 8],
            };
            i += 1;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SegmentationError {
    InvalidStackTop,
    AlreadyLoaded,
    NonNullFirstEntry,
    MissingTss,
    DuplicateTss,
    TssAtEnd { index: usize },
    TssSecondSlotOccupied { index: usize },
}

pub struct SegmentationBuilder<const N: usize> {
    descriptors: [SegmentDescriptor; N],
    tss: TaskStateSegment,
}

pub struct SegmentationStorage<const N: usize> {
    gdt: [u64; N],
    tss: TaskStateSegment,
    loaded: AtomicBool,
    _pin: PhantomPinned,
}

/// 최종 주소에서 준비를 마친 GDT와 TSS의 독점 대여.
pub struct Segmentation<'a, const N: usize> {
    storage: Pin<&'a mut SegmentationStorage<N>>,
    tss_selector: SegmentSelector,
}

/// GDTR에 등록한 GDT와 TSS 저장소의 독점 대여.
pub struct LoadedSegmentation<'a, const N: usize> {
    _storage: Pin<&'a mut SegmentationStorage<N>>,
    tss_selector: SegmentSelector,
}

#[repr(C, packed)]
struct Gdtr {
    limit: u16,
    base: *mut u64,
}

const _: () = assert!(size_of::<Gdtr>() == 10);

impl<const N: usize> SegmentationStorage<N> {
    pub const fn new() -> Self {
        const {
            assert!(
                N >= 1 && N <= MAX_GDT_ENTRIES,
                "GDT 항목 수는 1..=8192여야 한다"
            )
        }
        Self {
            gdt: [0; N],
            tss: TaskStateSegment::new(),
            loaded: AtomicBool::new(false),
            _pin: PhantomPinned,
        }
    }
}

impl<const N: usize> SegmentationBuilder<N> {
    pub const fn new() -> Self {
        const {
            assert!(
                N >= 1 && N <= MAX_GDT_ENTRIES,
                "GDT 항목 수는 1..=8192여야 한다"
            )
        }
        Self {
            descriptors: [SegmentDescriptor::Null; N],
            tss: TaskStateSegment::new(),
        }
    }

    pub const fn set_descriptors(mut self, descriptors: [SegmentDescriptor; N]) -> Self {
        self.descriptors = descriptors;
        self
    }

    pub const fn set_tss(&mut self, tss: TaskStateSegment) {
        self.tss = tss;
    }

    /// 저장소에 GDT와 TSS를 기록하고, 저장소 안의 TSS 주소로 디스크립터를 완성한다.
    pub fn prepare<'a>(
        &self,
        mut storage: Pin<&'a mut SegmentationStorage<N>>,
    ) -> Result<Segmentation<'a, N>, SegmentationError> {
        if storage.loaded.load(Ordering::Relaxed) {
            return Err(SegmentationError::AlreadyLoaded);
        }
        let tss_index = self.validate_descriptors()?;

        // SAFETY: GDT가 GDTR에 등록되기 전이다. 독점 대여 아래에서 GDT와
        // TSS의 내용만 덮어쓰며, 고정된 저장소 자체를 이동하거나 교체하지 않는다.
        let tables = unsafe { storage.as_mut().get_unchecked_mut() };
        tables.tss = self.tss;
        let base = (&raw const tables.tss).expose_provenance() as u64;

        for (entry, descriptor) in tables.gdt.iter_mut().zip(self.descriptors.iter()) {
            *entry = match *descriptor {
                SegmentDescriptor::Null | SegmentDescriptor::Tss => 0,
                SegmentDescriptor::Code64(code) => code.encode(),
                SegmentDescriptor::Data(data) => data.encode(),
            };
        }

        // 64비트 available TSS, present, DPL 0, 바이트 단위 limit.
        let limit = (size_of::<TaskStateSegment>() - 1) as u64;
        tables.gdt[tss_index] =
            limit | ((base & 0x00ff_ffff) << 16) | (0x89 << 40) | (((base >> 24) & 0xff) << 56);
        tables.gdt[tss_index + 1] = base >> 32;

        // validate_descriptors가 0번을 제외하고, 빌더 생성자가 최대 인덱스를 제한한다.
        let tss_selector = SegmentSelector::encode_kernel_gdt(tss_index);
        Ok(Segmentation {
            storage,
            tss_selector,
        })
    }

    fn validate_descriptors(&self) -> Result<usize, SegmentationError> {
        if !matches!(self.descriptors.first(), Some(SegmentDescriptor::Null)) {
            return Err(SegmentationError::NonNullFirstEntry);
        }

        let mut tss_index = None;
        for (index, descriptor) in self.descriptors.iter().enumerate().skip(1) {
            if !matches!(descriptor, SegmentDescriptor::Tss) {
                continue;
            }
            if tss_index.is_some() {
                return Err(SegmentationError::DuplicateTss);
            }
            match self.descriptors.get(index + 1) {
                None => return Err(SegmentationError::TssAtEnd { index }),
                Some(SegmentDescriptor::Null) => tss_index = Some(index),
                Some(_) => return Err(SegmentationError::TssSecondSlotOccupied { index }),
            }
        }
        tss_index.ok_or(SegmentationError::MissingTss)
    }
}

impl<const N: usize> LoadedSegmentation<'_, N> {
    /// 이 GDT의 TSS 선택자를 반환한다. TR은 `load_tr`에서 따로 갱신한다.
    pub fn tss_selector(&self) -> SegmentSelector {
        self.tss_selector
    }
}

/// `lgdt`로 현재 CPU의 GDTR을 갱신한다.
///
/// 커널은 적재한 저장소를 해당 논리 CPU 전용으로 두고 실행이 끝날 때까지 유지한다.
/// 전환 중 예외나 NMI가 발생할 수 있으므로 새 GDT와 기존 TSS·스택이 함께 유효해야 한다.
///
/// # Safety
/// 반환 토큰을 버린 뒤에도 CPU가 GDT에 접근할 수 있는 동안에는 초기화된 GDT가
/// 같은 주소에 살아 있어야 하며, CPU와 Rust의 접근은 참조의 별칭 규칙을 지키고
/// 데이터 경쟁을 일으키지 않아야 한다. 전환 중 예외나 NMI가 Rust 실행 규약에
/// 맞지 않는 코드를 실행하거나 다른 용도의 메모리를 스택으로 사용해서는 안 된다.
pub unsafe fn load_segmentation<'a, const N: usize>(
    segmentation: Segmentation<'a, N>,
    _privilege: &KernelPrivilege<'_>,
) -> LoadedSegmentation<'a, N> {
    let Segmentation {
        mut storage,
        tss_selector,
    } = segmentation;
    storage.loaded.store(true, Ordering::Relaxed);

    // SAFETY: 준비된 저장소의 독점 대여로부터 GDT의 원시 주소를 얻는다.
    // Pin을 해제하거나 저장소를 이동하지 않으며, 이 가변 재대여는 명령 전에 끝난다.
    let gdt = unsafe { (&raw mut storage.as_mut().get_unchecked_mut().gdt).cast() };
    let gdtr = Gdtr {
        limit: (size_of::<[u64; N]>() - 1) as u16,
        base: gdt,
    };

    // SAFETY: gdtr은 명령이 읽을 유효한 10바이트를 제공한다. prepare는 고정
    // 저장소에 GDT를 작성했고, gdtr의 원시 포인터가 그 GDT를 가리킨다. 호출자는
    // 등록 후 GDT의 수명과 접근 규칙 및 전환 중의 실행 규약을 보장한다.
    unsafe {
        asm!(
            "lgdt [{gdtr}]",
            gdtr = in(reg) &raw const gdtr,
            options(nostack, preserves_flags),
        );
    }
    LoadedSegmentation {
        _storage: storage,
        tss_selector,
    }
}

/// 현재 CPU의 CS를 갱신하고 호출부로 돌아온다.
///
/// 적재할 수 없는 코드 선택자는 CPU 예외를 발생시킨다.
///
/// # Safety
/// `retfq`가 성공하면 호출부의 64비트 코드가 원래의 RSP와 실행 규약으로 이어져야 한다.
/// 두 `push`가 쓰는 16바이트는 이 코드에 허용된 스택 공간이어야 한다.
/// CPU가 디스크립터를 읽거나 accessed 비트를 쓰는 동안 그 메모리는 유효해야 하며,
/// 접근은 Rust 참조의 별칭 규칙을 지키고 데이터 경쟁을 일으키지 않아야 한다.
pub unsafe fn reload_cs(selector: SegmentSelector, _privilege: &KernelPrivilege<'_>) {
    // SAFETY: 호출자가 스택 공간과 디스크립터 메모리의 접근 규칙을 보장한다.
    // 두 push와 retfq는 한 쌍으로 RSP를 복원한다. 호출자가 보장한 실행 규약에
    // 따라 블록 내부의 다음 위치에서 64비트 실행을 이어간다.
    unsafe {
        asm!(
            "push {selector}",
            "lea {resume}, [rip + 2f]",
            "push {resume}",
            "retfq",
            "2:",
            selector = in(reg) u64::from(selector.0),
            resume = lateout(reg) _,
            options(preserves_flags),
        );
    }
}

/// 현재 CPU의 SS를 갱신한다.
///
/// SS에 적재할 수 없는 선택자는 CPU 예외를 발생시킨다.
///
/// # Safety
/// CPU가 디스크립터를 읽거나 accessed 비트를 쓰는 동안 그 메모리는 유효해야 하며,
/// 접근은 Rust 참조의 별칭 규칙을 지키고 데이터 경쟁을 일으키지 않아야 한다.
pub unsafe fn set_ss(selector: SegmentSelector, _privilege: &KernelPrivilege<'_>) {
    // SAFETY: 호출자가 디스크립터 메모리의 접근 규칙을 보장한다.
    // asm!은 GDT의 읽기와 쓰기를 허용하며, mov ss는 RSP를 변경하지 않는다.
    unsafe {
        asm!("mov ss, {selector:x}", selector = in(reg) selector.0,
            options(nostack, preserves_flags));
    }
}

/// `ltr`로 현재 CPU의 TR을 갱신한다.
///
/// 선택자는 사용 가능한 64비트 TSS 디스크립터를 가리켜야 명령이 성공한다.
/// 이미 busy인 디스크립터는 CPU 예외를 발생시킨다.
///
/// # Safety
/// CPU가 디스크립터를 읽고 busy 비트를 쓰는 동안 그 메모리는 유효해야 하며,
/// 접근은 Rust 참조의 별칭 규칙을 지키고 데이터 경쟁을 일으키지 않아야 한다.
/// CPU가 설치된 TSS를 읽을 수 있는 동안 TSS의 수명과 주소를 유지해야 한다.
/// RSP·IST 슬롯을 사용해 스택을 전환하면 CPU와 핸들러가 해당 스택에 쓰는 범위는
/// 그 용도로 확보한 메모리 안에 있어야 하고, 핸들러의 실행 규약을 만족해야 한다.
pub unsafe fn load_tr(selector: SegmentSelector, _privilege: &KernelPrivilege<'_>) {
    // SAFETY: 호출자가 busy 비트 갱신을 포함한 디스크립터 접근과 설치된 TSS 및
    // 스택의 사용 조건을 보장한다. asm!은 GDT의 읽기와 쓰기를 허용한다.
    unsafe {
        asm!("ltr {selector:x}", selector = in(reg) selector.0,
            options(nostack, preserves_flags));
    }
}
