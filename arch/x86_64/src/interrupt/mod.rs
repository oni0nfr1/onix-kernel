//! x86-64 IDT와 예외 진입 프레임.

use core::{
    arch::asm,
    marker::PhantomData,
    mem::{MaybeUninit, offset_of, size_of},
};

use kernel_privilege::KernelPrivilege;

use crate::segmentation::SegmentSelector;

#[repr(C)]
struct IdtEntry {
    offset_low: u16,
    selector: u16,
    flags: u16,
    offset_mid: u16,
    offset_high: u32,
    reserved: u32,
}

const _: () = {
    assert!(size_of::<IdtEntry>() == 16);
    assert!(offset_of!(IdtEntry, flags) == 4);
    assert!(offset_of!(IdtEntry, offset_high) == 8);
    assert!(offset_of!(IdtEntry, reserved) == 12);
};

impl IdtEntry {
    const fn missing() -> Self {
        Self {
            offset_low: 0,
            selector: 0,
            flags: 0,
            offset_mid: 0,
            offset_high: 0,
            reserved: 0,
        }
    }

    fn set_handler_address(&mut self, address: u64) {
        self.offset_low = address as u16;
        self.offset_mid = (address >> 16) as u16;
        self.offset_high = (address >> 32) as u32;
    }

    fn set_selector(&mut self, selector: SegmentSelector) {
        self.selector = selector.as_raw();
    }

    fn set_interrupt_gate(&mut self) {
        self.flags = (self.flags & !(0xf << 8)) | (0xe << 8);
    }

    fn set_present(&mut self, present: bool) {
        self.flags = (self.flags & !(1 << 15)) | (u16::from(present) << 15);
    }
}

/// CPU가 참조하는 IDT의 엔트리 배열.
#[repr(C, align(16))]
pub struct IdtStorage {
    entries: [IdtEntry; 256],
}

const _: () = assert!(size_of::<IdtStorage>() == 4096);

/// CPU가 예외 진입 시 저장하는 64비트 프레임. 별도 오류 코드는 포함하지 않는다.
#[repr(C)]
pub struct InterruptStackFrame {
    instruction_pointer: u64,
    code_segment: u64,
    cpu_flags: u64,
    stack_pointer: u64,
    stack_segment: u64,
}

const _: () = {
    assert!(size_of::<InterruptStackFrame>() == 40);
    assert!(offset_of!(InterruptStackFrame, instruction_pointer) == 0);
    assert!(offset_of!(InterruptStackFrame, code_segment) == 8);
    assert!(offset_of!(InterruptStackFrame, cpu_flags) == 16);
    assert!(offset_of!(InterruptStackFrame, stack_pointer) == 24);
    assert!(offset_of!(InterruptStackFrame, stack_segment) == 32);
};

/// 벡터 `N`에 등록할 수 있는 핸들러의 타입을 지정한다.
///
/// # Safety
/// `Handler`는 벡터 `N`의 CPU 진입 ABI와 맞아야 한다. 스택 프레임의 배치,
/// 오류 코드 유무, 복귀 시 스택 처리 규칙을 지켜야 한다. `handler_address`는
/// 받은 함수의 진입 주소를 반환해야 한다.
pub unsafe trait InterruptVector<const N: u8> {
    type Handler;

    fn handler_address(handler: Self::Handler) -> u64;
}

/// 호출자가 제공한 저장소에 IDT를 작성한다.
pub struct IdtBuilder<'a, V> {
    storage: &'a mut IdtStorage,
    code_selector: SegmentSelector,
    _vectors: PhantomData<fn() -> V>,
}

impl<'a, V> IdtBuilder<'a, V> {
    /// 전달받은 저장소에서 전체 IDT를 미등록 상태로 초기화한다.
    pub fn new(storage: &'a mut MaybeUninit<IdtStorage>, code_selector: SegmentSelector) -> Self {
        // SAFETY: storage는 IdtStorage 한 개를 쓰기에 충분하고 정렬된 독점 메모리다.
        // 모든 필드가 정수이므로 0으로 채우면 모든 엔트리가 유효한 미등록 값이 된다.
        let storage = unsafe {
            storage.as_mut_ptr().write_bytes(0, 1);
            storage.assume_init_mut()
        };
        Self {
            storage,
            code_selector,
            _vectors: PhantomData,
        }
    }

    /// 벡터 `N`의 엔트리에 해당 벡터의 ABI를 따르는 핸들러를 등록한다.
    pub fn install<const N: u8>(&mut self, handler: <V as InterruptVector<N>>::Handler)
    where
        V: InterruptVector<N>,
    {
        let mut entry = IdtEntry::missing();
        entry.set_handler_address(V::handler_address(handler));
        entry.set_selector(self.code_selector);
        entry.set_interrupt_gate();
        entry.set_present(true);
        self.storage.entries[usize::from(N)] = entry;
    }
}

#[repr(C, packed)]
struct Idtr {
    limit: u16,
    base: *const IdtStorage,
}

const _: () = assert!(size_of::<Idtr>() == 10);

/// 작성한 IDT를 `lidt`로 현재 CPU에 등록한다.
///
/// # Safety
/// CPU가 IDT를 참조하는 동안 초기화된 테이블을 같은 가상 주소에 유지하고,
/// 그 메모리를 재사용하거나 CPU의 읽기와 충돌하는 접근을 해서는 안 된다.
/// 선택자가 가리키는 코드 세그먼트와 핸들러 코드, CPU와 핸들러가 사용하는
/// 스택은 예외 진입과 복귀에서 Rust의 메모리 규칙과 실행 규약을 만족해야 한다.
pub unsafe fn load_idt<V>(idt: IdtBuilder<'_, V>, _privilege: &KernelPrivilege<'_>) {
    let idtr = Idtr {
        limit: (size_of::<IdtStorage>() - 1) as u16,
        base: &raw const *idt.storage,
    };

    // SAFETY: idtr은 lidt가 읽을 10바이트이며, base와 limit은 초기화된 IDT의
    // 범위를 지정한다. 호출자가 적재 이후의 메모리 수명과 접근 규칙, 핸들러 진입과
    // 복귀에 사용하는 코드와 스택의 실행 규약을 보장한다.
    unsafe {
        asm!("lidt [{idtr}]", idtr = in(reg) &raw const idtr,
            options(nostack, preserves_flags));
    }
}
