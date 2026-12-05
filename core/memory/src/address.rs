
/// 컴퓨터의 물리 메모리 주소를 나타내는 트레잇이다.
/// 
/// 프로그램에서 암시적으로 사용하는 가상 메모리 주소와는 달리 물리 메모리 주소는 usize 크기와 일치하지 않을 수도 있으므로
/// `Self::Raw`가 `usize` 크기와 일치하지 않을 수 있다.
pub trait PhysAddress: Copy + Eq + Ord {
    type Raw: Copy + Eq + Ord;

    /// 물리 메모리 주소를 정수형으로 변환한다.
    fn as_raw(self) -> Self::Raw;
}

/// 컴퓨터의 가상 메로리 주소를 나타내는 트레잇이다.
pub trait VirtAddress: Copy + Eq + Ord + Into<usize> {}
