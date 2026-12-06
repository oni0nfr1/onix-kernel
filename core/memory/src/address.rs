
/// 컴퓨터의 물리 메모리 주소를 나타내는 트레잇이다.
/// 
/// 프로그램에서 암시적으로 사용하는 가상 메모리 주소와는 달리 물리 메모리 주소는 usize 크기와 일치하지 않을 수도 있으므로
/// `Self::Raw`가 `usize` 크기와 일치하지 않을 수 있다.
pub trait PhysAddress: Copy + Eq + Ord {
    type Raw: Copy + Eq + Ord;

    /// 물리 메모리 주소를 정수형으로 변환한다.
    fn as_raw(self) -> Self::Raw;
}

/// 컴퓨터의 가상 메모리 주소를 나타내는 트레잇이다.
///
/// 지금 코드를 실행하는 CPU의 주소 공간에 속한 주소, 즉 포인터의 주소를 나타낸다.
/// 따라서 모든 값은 `usize`로 손실 없이 변환된다. 반대로 `usize`에서 만들 때는
/// 아키텍처가 정한 유효 범위(canonical 주소 등)를 검사하므로 실패할 수 있다.
/// 주소 값을 만들 뿐이며, 그 주소에 접근할 수 있음을 보장하지 않는다.
pub trait VirtAddress: Copy + Eq + Ord + Into<usize> + TryFrom<usize> {}
