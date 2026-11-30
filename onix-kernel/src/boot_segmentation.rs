use core::pin::Pin;

use kernel_privilege::KernelPrivilege;
use x86_64::segmentation::{
    Code64Descriptor, DataDescriptor, PrivilegeLevel, SegmentDescriptor, SegmentSelector,
    SegmentationBuilder, SegmentationStorage, load_segmentation, load_tr, reload_cs, set_ss,
};

// Limine의 CS(0x28) 및 SS·DS·ES·FS·GS(0x30) 선택자를 새 GDT에서도 유지한다.
const CODE_INDEX: usize = 0x28 >> 3;
const DATA_INDEX: usize = 0x30 >> 3;
const TSS_INDEX: usize = DATA_INDEX + 1;
const GDT_ENTRIES: usize = TSS_INDEX + 2;

pub(super) const CODE_SELECTOR: SegmentSelector = SegmentSelector::kernel_gdt(CODE_INDEX).unwrap();
const DATA_SELECTOR: SegmentSelector = SegmentSelector::kernel_gdt(DATA_INDEX).unwrap();

static BUILDER: SegmentationBuilder<GDT_ENTRIES> = {
    let mut descriptors = [SegmentDescriptor::Null; GDT_ENTRIES];
    descriptors[CODE_INDEX] =
        SegmentDescriptor::Code64(Code64Descriptor::new(PrivilegeLevel::Ring0));
    descriptors[DATA_INDEX] = SegmentDescriptor::Data(DataDescriptor::new(PrivilegeLevel::Ring0));
    descriptors[TSS_INDEX] = SegmentDescriptor::Tss;
    SegmentationBuilder::new().set_descriptors(descriptors)
};
static mut STORAGE: SegmentationStorage<GDT_ENTRIES> = SegmentationStorage::new();

/// Limine의 선택자 배치를 유지하면서 커널의 GDT와 TSS를 설치한다.
///
/// # Safety
/// Limine에서 진입한 부트 CPU의 초기화 경로에서 한 번만 호출해야 한다.
pub(super) unsafe fn init_boot_segmentation(privilege: &KernelPrivilege<'_>) {
    // SAFETY: 이 함수는 부트 CPU에서 한 번만 호출된다. 그 CPU가 독점하는
    // 정적 저장소는 커널 수명 동안 같은 주소에 있으며 이동하거나 해제하지 않는다.
    let storage = unsafe { Pin::new_unchecked(&mut *(&raw mut STORAGE)) };
    let segmentation = BUILDER.prepare(storage).expect("invalid boot GDT layout");

    // SAFETY: 준비된 GDT가 Limine의 코드·데이터 선택자를 같은 슬롯에 보존하고
    // 새 TSS와 함께 커널 이미지에 계속 매핑된다. 기존 스택도 유지된다.
    // 이 부팅 단계는 인터럽트를 활성화하거나 RSP·IST 슬롯을 사용하지 않는다.
    let loaded = unsafe { load_segmentation(segmentation, privilege) };

    // SAFETY: 이 CPU의 새 GDT에 64비트 코드, 쓰기 가능한 데이터, 사용 가능한
    // TSS 디스크립터가 있다. 접근 비트는 준비 시 설정되었으며, TSS의 busy 비트
    // 쓰기와 충돌하는 접근이 없다. CS는 같은 64비트 코드와 스택으로 복귀한다.
    unsafe {
        reload_cs(CODE_SELECTOR, privilege);
        set_ss(DATA_SELECTOR, privilege);
        load_tr(loaded.tss_selector(), privilege);
    }
}
