use core::num::NonZeroU16;

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) struct Lcr(u8);

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum DataBits {
    Five,
    Six,
    Seven,
    Eight,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum StopBits {
    One,
    Extended,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum ParityType {
    None,
    Even,
    Odd,
    Mark,
    Space,
}

impl Lcr {
    #[rustfmt::skip]    const DATA_LEN_CODE_MASK: u8  = 0b0000_0011;
    #[rustfmt::skip]    const STOP_BITS_CODE_MASK: u8 = 0b0000_0100;
    #[rustfmt::skip]    const PARITY_CODE_MASK: u8    = 0b0011_1000;
    #[rustfmt::skip]    const BREAK_CONTROL_MASK: u8  = 0b0100_0000;
    #[rustfmt::skip]    const DLAB_MASK: u8           = 0b1000_0000;

    pub(crate) const fn new() -> Self {
        Self(0b0000_0000)
    }

    pub(crate) const fn data_size(&self, cfg: DataBits) -> Self {
        #[rustfmt::skip]
        let encoded = match cfg {
            DataBits::Five  => 0b0000_0000,
            DataBits::Six   => 0b0000_0001,
            DataBits::Seven => 0b0000_0010,
            DataBits::Eight => 0b0000_0011,
        };

        Self((self.0 & !Self::DATA_LEN_CODE_MASK) | encoded)
    }

    pub(crate) const fn stop_bit(&self, cfg: StopBits) -> Self {
        #[rustfmt::skip]
        let encoded = match cfg {
            StopBits::One      => 0b0000_0000,
            StopBits::Extended => 0b0000_0100,
        };

        Self((self.0 & !Self::STOP_BITS_CODE_MASK) | encoded)
    }

    pub(crate) const fn parity(&self, cfg: ParityType) -> Self {
        #[rustfmt::skip]
        let encoded = match cfg {
            ParityType::None  => 0b0000_0000,
            ParityType::Even  => 0b0001_1000,
            ParityType::Odd   => 0b0000_1000,
            ParityType::Mark  => 0b0010_1000,
            ParityType::Space => 0b0011_1000,
        };

        Self((self.0 & !Self::PARITY_CODE_MASK) | encoded)
    }

    pub(crate) const fn break_control(&self, value: bool) -> Self {
        #[rustfmt::skip]
        let encoded = match value {
            true  => 0b0100_0000,
            false => 0b0000_0000,
        };

        Self((self.0 & !Self::BREAK_CONTROL_MASK) | encoded)
    }

    pub(crate) const fn dlab(&self, value: bool) -> Self {
        #[rustfmt::skip]
        let encoded = match value {
            true  => 0b1000_0000,
            false => 0b0000_0000,
        };

        Self((self.0 & !Self::DLAB_MASK) | encoded)
    }
}

impl From<u8> for Lcr {
    fn from(value: u8) -> Self {
        Self(value)
    }
}

impl From<Lcr> for u8 {
    fn from(value: Lcr) -> Self {
        value.0
    }
}

pub(crate) struct Lsr(u8);

impl Lsr {
    #[allow(unused)]
    pub(crate) const fn new() -> Self {
        Self(0b0000_0000)
    }

    #[allow(unused)]
    pub(crate) const fn data_received(&self) -> bool {
        (self.0 & 0b0000_0001) != 0
    }

    #[allow(unused)]
    pub(crate) const fn overrun_error(&self) -> bool {
        (self.0 & 0b0000_0010) != 0
    }

    #[allow(unused)]
    pub(crate) const fn parity_error(&self) -> bool {
        (self.0 & 0b0000_0100) != 0
    }

    #[allow(unused)]
    pub(crate) const fn framing_error(&self) -> bool {
        (self.0 & 0b0000_1000) != 0
    }

    #[allow(unused)]
    pub(crate) const fn break_interrupt(&self) -> bool {
        (self.0 & 0b0001_0000) != 0
    }

    pub(crate) const fn thr_empty(&self) -> bool {
        (self.0 & 0b0010_0000) != 0
    }

    #[allow(unused)]
    pub(crate) const fn transmitter_empty(&self) -> bool {
        (self.0 & 0b0100_0000) != 0
    }

    #[allow(unused)]
    pub(crate) const fn fifo_error(&self) -> bool {
        (self.0 & 0b1000_0000) != 0
    }
}

impl From<u8> for Lsr {
    fn from(value: u8) -> Self {
        Self(value)
    }
}

impl From<Lsr> for u8 {
    fn from(value: Lsr) -> Self {
        value.0
    }
}

pub struct LineConfig {
    data_bits: DataBits,
    stop_bits: StopBits,
    parity_type: ParityType,
    baud_divisor: NonZeroU16,
}

impl LineConfig {
    pub const fn new(
        data_bits: DataBits,
        stop_bits: StopBits,
        parity_type: ParityType,
        baud_divisor: NonZeroU16,
    ) -> Self {
        Self {
            data_bits,
            stop_bits,
            parity_type,
            baud_divisor,
        }
    }

    pub const fn data_bits(&self) -> DataBits {
        self.data_bits
    }

    pub const fn stop_bits(&self) -> StopBits {
        self.stop_bits
    }

    pub const fn parity_type(&self) -> ParityType {
        self.parity_type
    }

    pub const fn baud_divisor(&self) -> NonZeroU16 {
        self.baud_divisor
    }
}
