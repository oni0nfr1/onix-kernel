/// x86 I/O 포트에서 한 바이트를 읽는다.
///
/// 현재 권한 수준과 I/O 권한 설정이 해당 포트 접근을 허용하지 않으면 #GP (General Protection Fault)를 발생시킨다.
///
/// # Safety
/// 호출자는 대상 하드웨어와 그 프로토콜이 요구하는 올바른 포트, 접근 폭과 순서를 지켜 포트 읽기를 수행해야 한다.
#[inline]
pub unsafe fn read_u8(port: u16) -> u8 {
    let value: u8;

    unsafe {
        core::arch::asm!(
            "in al, dx",
            in("dx") port,
            out("al") value,
            options(nomem, nostack, preserves_flags),
        );
    }

    value
}

/// x86 I/O 포트에서 한 바이트를 쓴다.
///
/// 현재 권한 수준과 I/O 권한 설정이 해당 포트 접근을 허용하지 않으면 #GP (General Protection Fault)를 발생시킨다.
///
/// # Safety
/// 호출자는 대상 하드웨어와 그 프로토콜이 요구하는 올바른 포트, 접근 폭과 순서를 지켜 포트 쓰기를 수행해야 한다.
#[inline]
pub unsafe fn write_u8(port: u16, value: u8) {
    unsafe {
        core::arch::asm!(
            "out dx, al",
            in("dx") port,
            in("al") value,
            options(nomem, nostack, preserves_flags),
        );
    }
}

/// x86 I/O 포트에서 16비트 데이터를 읽는다.
///
/// 현재 권한 수준과 I/O 권한 설정이 해당 포트 접근을 허용하지 않으면 #GP (General Protection Fault)를 발생시킨다.
///
/// # Safety
/// 호출자는 대상 하드웨어와 그 프로토콜이 요구하는 올바른 포트, 접근 폭과 순서를 지켜 포트 쓰기를 수행해야 한다.
#[inline]
pub unsafe fn read_u16(port: u16) -> u16 {
    let value: u16;

    unsafe {
        core::arch::asm!(
            "in ax, dx",
            in("dx") port,
            out("ax") value,
            options(nomem, nostack, preserves_flags),
        )
    }

    value
}

/// x86 I/O 포트에서 16비트 데이터를 쓴다.
///
/// 현재 권한 수준과 I/O 권한 설정이 해당 포트 접근을 허용하지 않으면 #GP (General Protection Fault)를 발생시킨다.
///
/// # Safety
/// 호출자는 대상 하드웨어와 그 프로토콜이 요구하는 올바른 포트, 접근 폭과 순서를 지켜 포트 쓰기를 수행해야 한다.
#[inline]
pub unsafe fn write_u16(port: u16, value: u16) {
    unsafe {
        core::arch::asm!(
            "out dx, ax",
            in("dx") port,
            in("ax") value,
            options(nomem, nostack, preserves_flags),
        )
    }
}

/// x86 I/O 포트에서 32비트 데이터를 읽는다.
///
/// 현재 권한 수준과 I/O 권한 설정이 해당 포트 접근을 허용하지 않으면 #GP (General Protection Fault)를 발생시킨다.
///
/// # Safety
/// 호출자는 대상 하드웨어와 그 프로토콜이 요구하는 올바른 포트, 접근 폭과 순서를 지켜 포트 쓰기를 수행해야 한다.
#[inline]
pub unsafe fn read_u32(port: u16) -> u32 {
    let value: u32;

    unsafe {
        core::arch::asm!(
            "in eax, dx",
            in("dx") port,
            out("eax") value,
            options(nomem, nostack, preserves_flags),
        )
    }

    value
}

/// x86 I/O 포트에서 32비트 데이터를 쓴다.
///
/// 현재 권한 수준과 I/O 권한 설정이 해당 포트 접근을 허용하지 않으면 #GP (General Protection Fault)를 발생시킨다.
///
/// # Safety
/// 호출자는 대상 하드웨어와 그 프로토콜이 요구하는 올바른 포트, 접근 폭과 순서를 지켜 포트 쓰기를 수행해야 한다.
#[inline]
pub unsafe fn write_u32(port: u16, value: u32) {
    unsafe {
        core::arch::asm!(
            "out dx, eax",
            in("dx") port,
            in("eax") value,
            options(nomem, nostack, preserves_flags),
        )
    }
}