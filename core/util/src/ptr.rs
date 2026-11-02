use core::{ops::Deref, ptr::NonNull};

/// 존재하는 동안에 해당하는 메모리 영역이 유효하며 초기화된 형태로 값이 변하지 않는다는 것이 보장된 읽기 전용 바이트 뷰.
pub struct StableBytes {
    inner: NonNull<[u8]>
}

impl StableBytes {
    /// 바이트 영역의 시작 지점과 길이로 새 바이트 뷰를 생성한다.
    ///
    /// # Safety
    /// 이 생성자를 호출할 시에는 다음의 불변식을 만족해야 한다.
    ///
    /// - `ptr..ptr+len`의 메모리 영역이 생성된 바이트 뷰가 존재하는 동안 유효하고 각각의 바이트가 초기화된 `u8` 영역이다.
    /// - `ptr..ptr+len`의 메모리 영역은 하나의 할당 영역 안에 포함된다.
    /// - 생성된 바이트 뷰가 존재하는 동안 다른 주체에 의해 영역이 해제되거나 그 값이 변경되지 않는다.
    /// - 바이트 영역의 전체 크기가 `isize::MAX` 이하여야 하며, `ptr+len`이 주소 공간을 벗어나거나 wrap-around하지 않는다.
    pub unsafe fn from_raw_parts(ptr: NonNull<u8>, len: usize) -> Self {
        Self { inner: NonNull::slice_from_raw_parts(ptr, len) }
    }

    /// 정적 바이트 슬라이스 참조를 통해 새 바이트 뷰를 생성한다.
    ///
    /// # Examples
    /// ```
    /// static DATA: &[u8] = b"ONFT";
    /// let bytes = StableBytes::from_static(DATA);
    /// assert_eq!(&*bytes, b"ONFT");
    /// ```
    pub fn from_static(slice: &'static [u8]) -> Self {
        Self { inner: NonNull::from_ref(slice) }
    }
}

impl Deref for StableBytes {
    type Target = [u8];

    fn deref(&self) -> &Self::Target {
        unsafe { self.inner.as_ref() }
    }
}