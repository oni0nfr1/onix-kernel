use kernel_privilege::{ChildPrivilege, KernelPrivilege};



pub trait IoRegister {
    type Data;
    type Privilege<'a>: ChildPrivilege<KernelPrivilege<'a>>;

    /// I/O 레지스터에 데이터를 읽는다.
    ///
    /// # Safety
    /// - 호출자는 대상 레지스터가 유효하게 구성되어 있고 접근 가능한 상태임을 보장해야 한다.
    /// - 호출자는 이 레지스터에 대한 읽기가 현재 하드웨어/프로토콜에 따라 유효함을 보장해야 한다.
    /// - 호출자는 필요한 경우 하드웨어/프로토콜에 따라 이 레지스터에 대한 독점 접근이나 동기화를 확보해 두어야 한다.
    unsafe fn read<'a>(&self, privilege: &Self::Privilege<'a>) -> Self::Data;

    /// I/O 레지스터에 데이터를 쓴다.
    ///
    /// # Safety
    /// - 호출자는 대상 레지스터가 유효하게 구성되어 있고 접근 가능한 상태임을 보장해야 한다.
    /// - 호출자는 이 레지스터에 대한 쓰기가 현재 하드웨어/프로토콜에 따라 유효함을 보장해야 한다.
    /// - 호출자는 필요한 경우 하드웨어/프로토콜에 따라 이 레지스터에 대한 독점 접근이나 동기화를 확보해 두어야 한다.
    unsafe fn write<'a>(&self, value: Self::Data, privilege: &Self::Privilege<'a>);
}