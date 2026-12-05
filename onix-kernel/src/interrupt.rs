//! 부트 CPU의 IDT 초기화와 커널 예외 핸들러.

use core::{
    mem::{MaybeUninit, size_of},
    ptr,
};

use kernel_memory::{
    frame::FrameAllocator,
    page::PageSize,
    translation::PhysToVirt,
};
use kernel_privilege::KernelPrivilege;
use x86_64::{
    interrupt::{IdtBuilder, IdtStorage, InterruptStackFrame, InterruptVector, load_idt},
    memory::page::{Size4KiB, alloc::FrameAlloc},
    segmentation::SegmentSelector,
};

use crate::memory::HhdmTranslation;

const _: () = assert!(size_of::<IdtStorage>() == Size4KiB::SIZE);

struct KernelVectors;

macro_rules! unsafe_define_vector {
    ($number:literal, $handler:ty) => {
        // SAFETY: 매크로 호출부가 이 벡터의 CPU 진입 ABI와 핸들러 타입의 일치를 보장한다.
        unsafe impl InterruptVector<$number> for KernelVectors {
            type Handler = $handler;

            fn handler_address(handler: Self::Handler) -> u64 {
                handler as usize as u64
            }
        }
    };
}

// SAFETY: CPU는 벡터 3에 들어갈 때 InterruptStackFrame과 같은 배치의 프레임을
// 푸시하고 오류 코드는 푸시하지 않는다. 아래 ABI는 이 프레임을 받아 복귀한다.
unsafe_define_vector!(3, extern "x86-interrupt" fn(InterruptStackFrame));

macro_rules! install_vectors {
    ($builder:expr; $($number:literal => $handler:path),+ $(,)?) => {{
        let builder = &mut *($builder);
        $(builder.install::<$number>($handler);)+
    }};
}

fn install_boot_handlers(idt: &mut IdtBuilder<'_, KernelVectors>) {
    install_vectors!(idt;
        3 => breakpoint_handler,
    );
}

// CPU가 저장한 RIP는 int3 다음 명령을 가리키므로 그대로 복귀한다.
extern "x86-interrupt" fn breakpoint_handler(_frame: InterruptStackFrame) {}

/// 부트 CPU가 사용할 IDT 프레임을 확보하고, 커널 핸들러를 등록해 적재한다.
///
/// # Safety
/// `translation`은 할당기가 제공한 프레임을 쓰기 가능한 HHDM 주소로 변환해야 한다.
/// CPU가 IDT를 참조하는 동안 해당 프레임과 매핑을 유지해야 한다. 예외 진입과
/// 복귀에 쓰는 코드 세그먼트와 스택은 등록된 핸들러의 실행 규약을 만족해야 한다.
pub(super) unsafe fn init_boot_idt(
    allocator: &mut FrameAlloc<'_, HhdmTranslation<'_>>,
    translation: &HhdmTranslation<'_>,
    code_selector: SegmentSelector,
    privilege: &KernelPrivilege<'_>,
) {
    let frame = FrameAllocator::<Size4KiB>::allocate(allocator)
        .expect("failed to allocate the boot IDT frame");
    let address = translation
        .to_virt(frame.start_address())
        .expect("the boot IDT frame should have an HHDM address");
    assert!(address.as_u64() != 0 && address.as_u64().is_multiple_of(Size4KiB::SIZE as u64));
    let storage =
        ptr::with_exposed_provenance_mut::<MaybeUninit<IdtStorage>>(address.as_u64() as usize);

    // SAFETY: 할당기가 프레임 전체를 독점으로 제공한다. 주소는 널이 아니며 페이지에
    // 정렬되어 있다. 호출자가 프레임 전체의 쓰기 가능한 HHDM 매핑을 보장하며,
    // MaybeUninit은 IDT를 작성하기 전의 메모리도 유효한 값으로 허용한다.
    let mut idt = IdtBuilder::<KernelVectors>::new(unsafe { &mut *storage }, code_selector);
    install_boot_handlers(&mut idt);

    // SAFETY: idt는 프레임에 전체 테이블을 초기화했다. 이 프레임은 할당 상태로
    // 남으며 호출자가 매핑과 접근 조건을 유지한다. 벡터 3의 ABI는 선언부에서
    // 확인했으며, 코드 세그먼트와 스택의 실행 규약은 호출자가 보장한다.
    unsafe { load_idt(idt, privilege) };
}
