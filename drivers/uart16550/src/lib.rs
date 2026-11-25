#![no_std]

pub mod fifo;
pub mod irq;
pub mod line;

use core::{fmt, num::NonZeroU16};

use kernel_io::register::IoRegister;

use crate::{
    fifo::Fcr,
    irq::Ier,
    line::{Lcr, LineConfig, Lsr},
};

pub struct Uart16550<R>
where
    R: IoRegister<Data = u8>,
{
    /// UART 16550 컨트롤러의 각 레지스터를 나타내는 필드이다.
    /// 각 인덱스는 16550 컨트롤러의 레지스터 offset과 일치한다.
    ///
    /// 16550 컨트롤러의 레지스터 맵은 다음과 같다:
    ///
    /// | Offset | DLAB  | 읽기 | 쓰기 | 용도                      |
    /// | -----: | :---: | ---- | ---- | ------------------------- |
    /// |   `+0` |   0   | RBR  | THR  | 수신 / 송신 데이터        |
    /// |   `+0` |   1   | DLL  | DLL  | Baud divisor 하위 8비트   |
    /// |   `+1` |   0   | IER  | IER  | 인터럽트 활성화           |
    /// |   `+1` |   1   | DLM  | DLM  | Baud divisor 상위 8비트   |
    /// |   `+2` |   -   | IIR  | FCR  | 인터럽트 상태 / FIFO 제어 |
    /// |   `+3` |   -   | LCR  | LCR  | 직렬 통신 형식 설정       |
    /// |   `+4` |   -   | MCR  | MCR  | 모뎀 제어                 |
    /// |   `+5` |   -   | LSR  | -    | 송수신 상태               |
    /// |   `+6` |   -   | MSR  | -    | 모뎀 상태                 |
    /// |   `+7` |   -   | SCR  | SCR  | Scratch register          |
    ///
    /// 이중 +3 오프셋의 LCR은 다음의 불변식을 만족한다:
    /// - 공개 메서드 진입 시점과 정상 반환 시점의 장치의 DLAB 값은 항상 0이다.
    reg: [R; 8],
}

impl<R> Uart16550<R>
where
    R: IoRegister<Data = u8>,
{
    /// UART 장치를 초기화한다.
    ///
    /// # Safety
    /// - `registers`의 레지스터는 모두 이 객체가 독점 소유하며, 다른 경로에서 사용되어서는 안 된다.
    /// - `registers`의 각 원소들은 그 인덱스가 16550 레지스터 offset과 일치하는 유효한 레지스터여야 한다.
    pub unsafe fn new<'a>(
        registers: [R; 8],
        config: LineConfig,
        privilege: &<R as IoRegister>::Privilege<'a>,
    ) -> Self {
        let mut uart = Self { reg: registers };

        uart.set_dlab(false, privilege); // DLAB = 0
        uart.set_ier(Ier::new(), privilege);

        uart.set_dlab(true, privilege); // DLAB = 1
        uart.set_baud_rate_divisor(config.baud_divisor(), privilege);

        let lcr = Lcr::new()
            .data_size(config.data_bits())
            .stop_bit(config.stop_bits())
            .parity(config.parity_type())
            .break_control(false)
            .dlab(false);

        uart.set_lcr(lcr, privilege); // DLAB = 0

        uart.set_fcr(Fcr::new(), privilege);

        uart
    }

    /// 장치의 DLAB을 주어진 값으로 설정한다.
    ///
    /// 호출 시점의 DLAB 값은 제한하지 않으나 반환 시 DLAB 값은 `value` 파라미터로 정해진다.
    fn set_dlab<'a>(&mut self, value: bool, privilege: &<R as IoRegister>::Privilege<'a>) {
        let lcr_dlab_applied = self.get_lcr(privilege).dlab(value);
        self.set_lcr(lcr_dlab_applied, privilege);
    }

    /// 장치의 LCR 값을 설정한다.
    ///
    /// 호출 시점의 DLAB 값은 제한하지 않으나 반환 시 DLAB 값은 `value` 파라미터의 LCR DLAB 값으로 정해진다.
    fn set_lcr<'a>(&mut self, value: Lcr, privilege: &<R as IoRegister>::Privilege<'a>) {
        // SAFETY: 레지스터 오프셋 +3 쓰기는 LCR 쓰기이다.
        unsafe { self.reg[3].write(value.into(), privilege) }
    }

    /// 현재 장치의 LCR 값을 반환한다.
    fn get_lcr<'a>(&self, privilege: &<R as IoRegister>::Privilege<'a>) -> Lcr {
        // SAFETY: 레지스터 오프셋 +3 읽기는 LCR 읽기이다.
        let byte = unsafe { self.reg[3].read(privilege) };
        Lcr::from(byte)
    }

    /// 장치의 IER 값을 설정한다.
    ///
    /// 함수 호출 시점에 DLAB = 0이어야 하며, 반환 시점에도 DLAB을 유지한다.
    fn set_ier<'a>(&mut self, value: Ier, privilege: &<R as IoRegister>::Privilege<'a>) {
        // SAFETY:
        // - 이 시점에서 DLAB = 0이 보장된다.
        // - DLAB = 0일 때 레지스터 오프셋 +1 쓰기는 IER 쓰기이다.
        unsafe {
            self.reg[1].write(value.into(), privilege);
        }
    }

    /// 현재 장치의 IER 값을 반환한다.
    ///
    /// 함수 호출 시점에 DLAB = 0이어야 하며, 반환 시점에도 DLAB을 유지한다.
    #[allow(unused)]
    fn get_ier<'a>(&self, privilege: &<R as IoRegister>::Privilege<'a>) -> Ier {
        // SAFETY:
        // - 이 시점에서 DLAB = 0이 보장된다.
        // - DLAB = 0일 때 레지스터 오프셋 +1 읽기는 IER 읽기이다.
        let byte = unsafe { self.reg[1].read(privilege) };
        Ier::from(byte)
    }

    fn set_fcr<'a>(&mut self, value: Fcr, privilege: &<R as IoRegister>::Privilege<'a>) {
        // SAFETY: 레지스터 오프셋 +2 쓰기는 FCR 쓰기이다.
        unsafe {
            self.reg[2].write(value.into(), privilege);
        }
    }

    /// UART 16550 장치의 baud rate divisor를 설정한다.
    ///
    /// 함수 호출 시점에 DLAB = 1이어야 하며, 반환 시점에도 DLAB을 유지한다.
    fn set_baud_rate_divisor<'a>(
        &mut self,
        divisor: NonZeroU16,
        privilege: &<R as IoRegister>::Privilege<'a>,
    ) {
        let low = divisor.get() as u8;
        let high = (divisor.get() >> 8) as u8;

        // SAFETY:
        // - 레지스터의 유효성과 접근의 적절성은 드라이버 구조체의 불변식과 함수 호출의 맥락으로 보장된다.
        // - 이 구조체는 각 레지스터를 독점적으로 소유한다.
        unsafe {
            self.reg[0].write(low, privilege);
            self.reg[1].write(high, privilege);
        }
    }

    /// UART 16550 장치의 baud rate divisor를 읽는다.
    ///
    /// 함수 호출 시점에 DLAB = 1이어야 하며, 반환 시점에도 DLAB을 유지한다.
    #[allow(unused)]
    fn get_baud_rate_divisor<'a>(
        &mut self,
        privilege: &<R as IoRegister>::Privilege<'a>,
    ) -> Option<NonZeroU16> {
        // SAFETY:
        // - 이 시점에서 장치의 DLAB은 1이며, 따라서 offset +0/+1은 각각 DLL/DLM이다.
        // - 이 구조체는 각 레지스터를 독점적으로 소유한다.
        let (low, high) = unsafe { (self.reg[0].read(privilege), self.reg[1].read(privilege)) };

        NonZeroU16::new((high as u16) << 8 | low as u16)
    }

    fn get_lsr<'a>(&self, privilege: &<R as IoRegister>::Privilege<'a>) -> Lsr {
        // SAFETY: 레지스터 오프셋 +5 읽기는 LSR 읽기이다.
        let byte = unsafe { self.reg[5].read(privilege) };
        Lsr::from(byte)
    }

    /// 현재 장치의 THR 레지스터에 한 바이트를 쓴다.
    ///
    /// 함수 호출 시점에 DLAB = 0이어야 하며, 반환 시점에도 DLAB을 유지한다.
    fn set_thr<'a>(&mut self, data: u8, privilege: &<R as IoRegister>::Privilege<'a>) {
        unsafe {
            self.reg[0].write(data, privilege);
        }
    }

    pub fn write_byte<'a>(&mut self, byte: u8, privilege: &<R as IoRegister>::Privilege<'a>) {
        while !self.get_lsr(privilege).thr_empty() {
            core::hint::spin_loop();
        }

        self.set_thr(byte, privilege);
    }

    pub fn write_str<'a>(&mut self, data: &str, privilege: &<R as IoRegister>::Privilege<'a>) {
        for byte in data.bytes() {
            self.write_byte(byte, privilege);
        }
    }

    pub fn writer<'a, 'p>(
        &'a mut self,
        privilege: &'a <R as IoRegister>::Privilege<'p>,
    ) -> UartWriter<'a, 'p, R> {
        UartWriter::new(self, privilege)
    }
}

pub struct UartWriter<'a, 'p, R>
where
    R: IoRegister<Data = u8>,
{
    device: &'a mut Uart16550<R>,
    privilege: &'a <R as IoRegister>::Privilege<'p>,
}

impl<'a, 'p, R> UartWriter<'a, 'p, R>
where
    R: IoRegister<Data = u8>,
{
    pub fn new(
        device: &'a mut Uart16550<R>,
        privilege: &'a <R as IoRegister>::Privilege<'p>,
    ) -> Self {
        Self { device, privilege }
    }
}

impl<'a, 'p, R> fmt::Write for UartWriter<'a, 'p, R>
where
    R: IoRegister<Data = u8>,
{
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        self.device.write_str(s, self.privilege);
        Ok(())
    }
}
