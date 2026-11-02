use core::marker::PhantomData;

use kernel_io::register::IoRegister;
use kernel_privilege::{KernelPrivilege, define_privilege};

use crate::port;

define_privilege!(PortPrivilege, KernelPrivilege);

pub struct PortReg<T> {
    port: u16,
    port_data: PhantomData<T>
}

impl PortReg<u8> {
    pub fn new(port: u16) -> Self {
        Self {
            port,
            port_data: PhantomData,
        }
    }
}

impl IoRegister for PortReg<u8> {
    type Data = u8;
    type Privilege<'a> = PortPrivilege<'a>;

    #[inline]
    unsafe fn read<'a>(&self, _privilege: &<Self as IoRegister>::Privilege<'a>) -> Self::Data {
        // SAFETY: 포트 읽기의 유효성은 이 함수의 안전 계약으로 보장된다.
        unsafe { port::read_u8(self.port) }
    }

    #[inline]
    unsafe fn write<'a>(&self, value: Self::Data, _privilege: &<Self as IoRegister>::Privilege<'a>) {
        // SAFETY: 포트 쓰기의 유효성은 이 함수의 안전 계약으로 보장된다.
        unsafe { port::write_u8(self.port, value) }
    }
}

impl PortReg<u16> {
    pub fn new(port: u16) -> Self {
        Self {
            port,
            port_data: PhantomData,
        }
    }
}

impl IoRegister for PortReg<u16> {
    type Data = u16;
    type Privilege<'a> = PortPrivilege<'a>;

    #[inline]
    unsafe fn read<'a>(&self, _privilege: &<Self as IoRegister>::Privilege<'a>) -> Self::Data {
        // SAFETY: 포트 읽기의 유효성은 이 함수의 안전 계약으로 보장된다.
        unsafe { port::read_u16(self.port) }
    }

    #[inline]
    unsafe fn write<'a>(&self, value: Self::Data, _privilege: &<Self as IoRegister>::Privilege<'a>) {
        // SAFETY: 포트 쓰기의 유효성은 이 함수의 안전 계약으로 보장된다.
        unsafe { port::write_u16(self.port, value) }
    }
}

impl PortReg<u32> {
    pub fn new(port: u16) -> Self {
        Self {
            port,
            port_data: PhantomData,
        }
    }
}

impl IoRegister for PortReg<u32> {
    type Data = u32;
    type Privilege<'a> = PortPrivilege<'a>;

    #[inline]
    unsafe fn read<'a>(&self, _privilege: &<Self as IoRegister>::Privilege<'a>) -> Self::Data {
        // SAFETY: 포트 읽기의 유효성은 이 함수의 안전 계약으로 보장된다.
        unsafe { port::read_u32(self.port) }
    }

    #[inline]
    unsafe fn write<'a>(&self, value: Self::Data, _privilege: &<Self as IoRegister>::Privilege<'a>) {
        // SAFETY: 포트 쓰기의 유효성은 이 함수의 안전 계약으로 보장된다.
        unsafe { port::write_u32(self.port, value) }
    }
}