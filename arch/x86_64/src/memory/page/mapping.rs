//! x86_64 4단계 페이지 테이블의 4KiB 매핑.

#![allow(dead_code, unused_variables, reason = "페이지 매퍼 API의 검토용 골격")]

use core::marker::PhantomData;

use kernel_memory::page::alloc::FrameAllocator;
use kernel_privilege::KernelPrivilege;

use kernel_memory::translation::PhysToVirt;

use crate::memory::{
    address::{PhysAddr, VirtAddr},
    page::{PhysFrame, Size4KiB, VirtPage},
};

/// 한 주소 공간의 변환 상태입니다.
pub struct AddressSpace {
    root: PhysFrame<Size4KiB>,
}

impl AddressSpace {
    /// 루트 프레임 주소를 저장합니다. 이 주소의 테이블 접근 권한은 생성하지 않습니다.
    pub fn from_root(root: PhysFrame<Size4KiB>) -> Self {
        todo!()
    }
}

pub struct PageMapper<'map, M: PhysToVirt<Phys = PhysAddr, Virt = VirtAddr>> {
    space: AddressSpace,
    table_access: &'map M,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PageFlags {
    pub writable: bool,
    pub executable: bool,
}

#[derive(Debug, Eq, PartialEq)]
pub enum MappingError {
    InvalidTableMapping,
    HugePageConflict,
    AlreadyMapped,
    IncompatiblePermissions,
}

#[derive(Debug, Eq, PartialEq)]
pub enum PrepareError<E> {
    Mapping(MappingError),
    TableFrameAllocation(E),
}

/// 중간 테이블이 준비된 미매핑 페이지입니다.
pub struct PreparedPage<'mapper> {
    entry: *mut u64,
    page: VirtPage<Size4KiB>,
    root: PhysFrame<Size4KiB>,
    flags: PageFlags,
    _mapper: PhantomData<&'mapper mut ()>,
}

impl<'map, M: PhysToVirt<Phys = PhysAddr, Virt = VirtAddr>> PageMapper<'map, M> {
    /// # Safety
    /// `space`는 수명이 유지되는 유효한 4단계 테이블을 가리켜야 합니다. 테이블에
    /// 접근하는 동안 `table_access`가 제공하는 가상 주소는 같은 테이블 메모리에
    /// 읽기·쓰기 가능하게 매핑되어 있어야 합니다. 이 매퍼로 수정할 테이블 항목에
    /// 대해 다른 소프트웨어 작성자나 접근과 충돌하는 Rust 참조가 없어야 합니다.
    pub unsafe fn new(space: AddressSpace, table_access: &'map M) -> Self {
        todo!()
    }

    /// 현재 CPU가 이 주소 공간을 사용하는지 확인합니다.
    pub fn is_current(&self, privilege: &KernelPrivilege<'_>) -> bool {
        todo!()
    }

    /// 중간 테이블을 확보하고 비어 있는 최하위 항목을 빌립니다.
    ///
    /// # Safety
    /// `table_frames`가 돌려주는 프레임은 `table_access`를 통해 쓰기 가능한 독점
    /// 할당 RAM이어야 하며, 연결된 테이블을 사용하는 동안 재사용되어서는 안 됩니다.
    pub unsafe fn prepare<A>(
        &mut self,
        page: VirtPage<Size4KiB>,
        flags: PageFlags,
        table_frames: &mut A,
        privilege: &KernelPrivilege<'_>,
    ) -> Result<PreparedPage<'_>, PrepareError<A::Error>>
    where
        A: FrameAllocator<Size4KiB, Frame = PhysFrame<Size4KiB>>,
    {
        todo!()
    }

    /// 4KiB 매핑을 제거하고, 매핑돼 있던 프레임 주소를 반환합니다.
    ///
    /// # Safety
    /// 이 매핑을 사용하는 참조와 접근이 모두 끝나야 합니다. 이 매핑은 현재 CPU의
    /// 활성 주소 공간이나 비활성 주소 공간 하나에 독점적으로 속해야 합니다.
    /// 현재 CPU의 활성 번역 컨텍스트 외에는 유효한 TLB 엔트리가 없어야 합니다.
    pub unsafe fn unmap(
        &mut self,
        page: VirtPage<Size4KiB>,
        privilege: &KernelPrivilege<'_>,
    ) -> Result<Option<PhysFrame<Size4KiB>>, MappingError> {
        todo!()
    }
}

impl PreparedPage<'_> {
    /// 준비한 항목에 프레임을 연결합니다.
    ///
    /// # Safety
    /// 프레임은 지정한 권한으로 매핑할 수 있고, 이 매핑을 사용하는 동안 유지되어야
    /// 합니다. 추가된 매핑을 통한 접근은 기존 매핑을 통해 접근하는 Rust 코드와
    /// 별칭 및 동시성 규칙을 지켜야 합니다. 현재 CPU의 활성 번역 컨텍스트 외에는
    /// 이 페이지에 대한 유효한 TLB 엔트리가 없어야 합니다.
    pub unsafe fn map(self, frame: PhysFrame<Size4KiB>, privilege: &KernelPrivilege<'_>) {
        todo!()
    }
}
