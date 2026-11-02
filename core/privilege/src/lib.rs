#![no_std]

use core::marker::PhantomData;

pub trait ChildPrivilege<P> {
    fn from_parent(parent: &P) -> Self;
}

pub trait ParentPrivilege<C> {
    fn lower(&self) -> C;
}

// TODO: GP -> P -> C 위계에서 GP -> C 관계와 같은 재귀적 자식 권한 관계 지원
impl<P, C> ParentPrivilege<C> for P
where
    C: ChildPrivilege<P>,
{
    fn lower(&self) -> C {
        C::from_parent(self)
    }
}

pub struct KernelPrivilege<'a>(PhantomData<(&'a (), *mut ())>);

impl<'a> KernelPrivilege<'a> {
    /// 테스트용 임시 생성자입니다.
    ///
    /// # Safety
    /// - 테스트 가정에 알맞는, 커널 권한이 있어야 하는 시점에 존재해야 합니다.
    /// - 테스트 상황에서 KernelPrivilege는 어떤 권한도 실제로 보장하지 않으므로 호스트의 실제 커널 권한을 가지고 있음을 보장할 필요는 없습니다.
    #[cfg(test)]
    pub unsafe fn new_unchecked() -> Self {
        Self(PhantomData)
    }
}

/// 커널 권한을 가지고 작업을 수행합니다.
///
/// # Safety
/// `f`를 호출하는 동안에 해당 실행 흐름이 커널 권한을 가지고 실행됨을 호출자가 보장해야 합니다.
#[inline]
pub unsafe fn with_kernel_privilege<R>(f: impl for<'p> FnOnce(KernelPrivilege<'p>) -> R) -> R {
    f(KernelPrivilege(PhantomData))
}

#[macro_export]
macro_rules! define_privilege {
    ($name:ident, $parent:ident) => {
        pub struct $name<'a>(core::marker::PhantomData<&'a $parent<'a>>);

        impl<'a> $crate::ChildPrivilege<$parent<'a>> for $name<'a> {
            fn from_parent(_parent: &$parent<'a>) -> Self {
                $name(core::marker::PhantomData)
            }
        }
    };
}

#[cfg(test)]
mod test {
    use super::*;

    define_privilege!(TestPrivilege, KernelPrivilege);

    #[test]
    fn test() {
        // SAFETY:
        // 테스트 상황에서 이 객체가 존재하는 동안 권한이 있는 것을 가정한다.
        // (테스트 상황에서 KernelPrivilege는 어떤 별도의 권한도 보장하지 않는다.)
        let privilege: KernelPrivilege = unsafe { KernelPrivilege::new_unchecked() };
        let _lower: TestPrivilege = privilege.lower();
    }
}
