#![no_std]
#![no_main]
#![feature(abi_x86_interrupt)]
#![feature(allocator_api)]

extern crate alloc;

mod boot_segmentation;
mod boot_test;
mod console;
mod heap;
mod interrupt;
mod memory;

use core::{fmt::Write, num::NonZeroU16, panic::PanicInfo};

use driver_fbuf::Framebuffer;
use driver_uart16550::{
    Uart16550,
    line::{DataBits, LineConfig, ParityType, StopBits},
};
use kernel_font::onft::v1::OnftFont as OnftV1;
use kernel_privilege::{KernelPrivilege, ParentPrivilege, with_kernel_privilege};
use kernel_screen::text::basic::BasicTextScreen;
use limine_boot::{device::framebuffer::LimineFramebufferResp, memory::Hhdm};
use x86_64::{
    io::register::PortReg,
    cpu::CpuInfo,
    memory::page::{Size1GiB, Size2MiB, Size4KiB},
};

use crate::console::BootConsole;

#[global_allocator]
static GLOBAL_ALLOCATOR: heap::RejectingGlobalAlloc = heap::RejectingGlobalAlloc;

static DEFAULT_FONT: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../assets/fonts/default.onft"
));

#[unsafe(no_mangle)]
extern "C" fn _start() -> ! {
    // SAFETY: 커널 초기화는 커널 권한을 가지고 진행된다.
    unsafe { with_kernel_privilege(kmain) }
}

fn kmain(privilege: KernelPrivilege) -> ! {
    // SAFETY: kmain은 Limine이 부트 CPU에서 시작하는 경로에서 한 번만 호출된다.
    unsafe { boot_segmentation::init_boot_segmentation(&privilege) };

    let cpu = CpuInfo::detect().expect("CPU should report a valid physical address width");

    let hhdm = Hhdm::from_request().expect("Limine should provide an HHDM offset");
    let translation = memory::HhdmTranslation::new(&hhdm, cpu.phys_addr_limit());
    let mut frame_allocator = memory::init_frame_allocator(&translation, cpu.phys_addr_limit());

    // SAFETY: Limine의 HHDM은 할당기에 넘긴 RAM을 쓰기 가능하게 매핑한다.
    // 이 부팅 경로는 프레임을 재사용하거나 그 매핑을 바꾸지 않는다. 부트 GDT의
    // CODE_SELECTOR는 현재 64비트 커널 코드를 가리키며 #BP는 같은 부트 스택을 쓴다.
    unsafe {
        interrupt::init_boot_idt(
            &mut frame_allocator,
            &translation,
            boot_segmentation::CODE_SELECTOR,
            &privilege,
        );
    }

    let response =
        LimineFramebufferResp::from_request().expect("failed to receive bootloader response");

    let fbuf = response
        .into_iter()
        .find_map(|info| Framebuffer::new(info).ok())
        .expect("system should have at least one framebuffer device");

    let font =
        OnftV1::parse(DEFAULT_FONT).expect("default font should be valid ONFT v1 font binary");

    let mut console = BootConsole::new(BasicTextScreen::new(fbuf, font));

    console.report(
        "4KiB Frame Allocation Test",
        boot_test::frame_allocation::<Size4KiB>(&mut frame_allocator),
    );
    console.report(
        "2MiB Frame Allocation Test",
        boot_test::frame_allocation::<Size2MiB>(&mut frame_allocator),
    );
    console.report(
        "1GiB Frame Allocation Test",
        boot_test::frame_allocation::<Size1GiB>(&mut frame_allocator),
    );
    console.report(
        "4KiB Frame Range Allocation Test",
        boot_test::frame_range_allocation::<Size4KiB>(&mut frame_allocator),
    );
    console.report(
        "2MiB Frame Range Allocation Test",
        boot_test::frame_range_allocation::<Size2MiB>(&mut frame_allocator),
    );

    // 이후로 프레임 할당기는 힙이 소유한다.
    let heap = memory::init_local_heap(frame_allocator, &hhdm, cpu.phys_addr_limit());
    console.report("Local Heap Test", boot_test::heap_allocation(&heap));

    halt(&privilege)
}

#[panic_handler]
fn _panic(info: &PanicInfo<'_>) -> ! {
    // SAFETY: 커널 패닉은 커널 권한을 가지고 처리된다(고 가정한다).
    unsafe { with_kernel_privilege(|privilege| crate::panic(info, privilege)) }
}

fn panic(info: &PanicInfo<'_>, privilege: KernelPrivilege) -> ! {
    let port_priv = privilege.lower();

    let com1_ports = [
        PortReg::<u8>::new(0x3F8),
        PortReg::<u8>::new(0x3F9),
        PortReg::<u8>::new(0x3FA),
        PortReg::<u8>::new(0x3FB),
        PortReg::<u8>::new(0x3FC),
        PortReg::<u8>::new(0x3FD),
        PortReg::<u8>::new(0x3FE),
        PortReg::<u8>::new(0x3FF),
    ];

    let config = LineConfig::new(
        DataBits::Eight,
        StopBits::One,
        ParityType::None,
        const { NonZeroU16::new(1).unwrap() },
    );

    // SAFETY: com1_ports는 COM1의 16550 레지스터를 오프셋 0부터 7까지 순서대로
    // 지정한다. 현재 부트 CPU의 이 패닉 경로만 COM1에 접근하며, 출력 후 정지한다.
    let mut uart = unsafe { Uart16550::new(com1_ports, config, &port_priv) };

    let _ = writeln!(uart.writer(&port_priv), "KERNEL PANIC: {}", info.message());

    halt(&privilege)
}

/// 이 명령을 실행시키고 있는 CPU의 논리 코어가 정지 상태로 진입합니다.
///
/// 인터럽트 등의 이유로 정지 상태에서 빠져나오더라도 이후 다시 정지 상태로 돌아오며, 반환하지 않으므로 이 뒤의 코드는 실행되지 않습니다.
fn halt(_privilege: &KernelPrivilege) -> ! {
    loop {
        // SAFETY: 함수의 동작 규칙에 따라 이 시점에서의 hlt 실행은 적절하다.
        unsafe { core::arch::asm!("hlt") }
    }
}
