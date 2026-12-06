//! 한 가지 크기의 객체를 페이지 하나짜리 slab에서 나눠 주는 캐시.

use core::{alloc::Layout, ptr::NonNull};

use kernel_memory::page::{PageSize, VirtPage, alloc::PageReclaimer};

/// slab 하나(페이지 하나)의 맨 앞에 놓이는 관리 정보다.
///
/// 객체는 헤더 뒤, 객체 정렬에 맞춘 첫 위치부터 빈틈없이 배치된다.
/// slab의 시작 주소는 페이지 크기에 정렬되므로(새 slab을 만들 때 검사한다),
/// 객체 주소를 페이지 크기로 내림하면 이 헤더의 주소가 된다.
struct SlabHeader<P: VirtPage> {
    /// 이 slab이 차지한 페이지. slab을 반환할 때 그대로 페이지 할당기에 돌려준다.
    page: P,
    /// 이 slab 안의 빈 객체 목록
    free: Option<NonNull<FreeObject>>,
    /// 사용 중인 객체 수
    in_use: usize,
    prev: Option<NonNull<SlabHeader<P>>>,
    next: Option<NonNull<SlabHeader<P>>>,
}

/// 빈 객체 자리에 겹쳐 쓰는 free list 노드다.
struct FreeObject {
    next: Option<NonNull<FreeObject>>,
}

/// slab 헤더들의 이중 연결 리스트다.
///
/// 불변식: 리스트의 모든 헤더는 이 리스트를 소유한 캐시가 만든 유효한 slab 헤더이며,
/// 각 헤더의 `prev`/`next`는 이 리스트 안의 순서를 그대로 나타낸다.
struct SlabList<P: VirtPage> {
    head: Option<NonNull<SlabHeader<P>>>,
    len: usize,
}

impl<P: VirtPage> SlabList<P> {
    const fn new() -> Self {
        Self { head: None, len: 0 }
    }

    /// # Safety
    /// `slab`은 유효한 slab 헤더를 가리켜야 하며 어떤 리스트에도 속해 있지 않아야 한다.
    unsafe fn push_front(&mut self, slab: NonNull<SlabHeader<P>>) {
        let slab_ptr = slab.as_ptr();
        // SAFETY: 호출자가 `slab`의 유효성을 보장하고, 리스트 불변식에 따라 기존 head도 유효하다.
        // 캐시가 `&mut self`로 독점 접근하므로 다른 참조와 겹치지 않는다.
        unsafe {
            (*slab_ptr).prev = None;
            (*slab_ptr).next = self.head;
            if let Some(head) = self.head {
                (*head.as_ptr()).prev = Some(slab);
            }
        }
        self.head = Some(slab);
        self.len += 1;
    }

    /// # Safety
    /// `slab`은 이 리스트에 속한 유효한 slab 헤더를 가리켜야 한다.
    unsafe fn remove(&mut self, slab: NonNull<SlabHeader<P>>) {
        let slab_ptr = slab.as_ptr();
        // SAFETY: 호출자가 `slab`이 이 리스트에 속함을 보장하고, 리스트 불변식에 따라 이웃 헤더도 유효하다.
        unsafe {
            let prev = (*slab_ptr).prev;
            let next = (*slab_ptr).next;
            match prev {
                Some(prev) => (*prev.as_ptr()).next = next,
                None => self.head = next,
            }
            if let Some(next) = next {
                (*next.as_ptr()).prev = prev;
            }
            (*slab_ptr).prev = None;
            (*slab_ptr).next = None;
        }
        self.len -= 1;
    }

    fn pop_front(&mut self) -> Option<NonNull<SlabHeader<P>>> {
        let head = self.head?;
        // SAFETY: head는 이 리스트에 속하며, 리스트 불변식에 따라 유효한 헤더다.
        unsafe { self.remove(head) };
        Some(head)
    }
}

/// 한 가지 배치(`Layout`)의 객체를 할당하는 SLAB 캐시다.
///
/// slab마다 `P::Size` 크기의 페이지 하나를 사용하며, slab은 상태에 따라
/// partial(일부 사용), full(모두 사용), empty(모두 빔) 리스트 중 하나에 속한다.
/// empty slab은 `release_empty`를 호출하기 전까지 페이지 할당기에 반환하지 않는다.
///
/// 캐시는 페이지 할당기를 소유하지 않고 호출마다 전달받는다.
/// 한 캐시에 항상 같은 페이지 할당기를 전달하는 것은 호출자의 책임이다.
///
/// 캐시를 drop해도 slab 페이지는 반환되지 않는다.
pub struct SlabCache<P: VirtPage> {
    /// 객체 하나의 배치. 크기는 정렬의 배수이며 free list 노드보다 작지 않다.
    object: Layout,
    /// slab 시작에서 첫 객체까지의 오프셋
    first_offset: usize,
    /// 불변식: 1 이상
    objects_per_slab: usize,
    partial: SlabList<P>,
    full: SlabList<P>,
    empty: SlabList<P>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SlabCacheInitError {
    /// 헤더를 제외한 slab 공간에 객체가 하나도 들어가지 않는다.
    ObjectTooLarge,
    /// 객체 정렬이 페이지 크기보다 크다.
    AlignmentTooLarge,
    /// 페이지 크기가 2의 거듭제곱이 아니다.
    InvalidPageSize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SlabAllocError<E> {
    /// 새 slab에 쓸 페이지를 할당하지 못했다.
    Page(E),
    /// 할당받은 페이지의 시작 주소가 페이지 크기에 정렬되어 있지 않거나 널 주소다.
    ///
    /// 받은 페이지는 페이지 할당기에 반환한 뒤 이 오류를 반환한다. 반환마저 실패하면 그 페이지는 누수된다.
    MisalignedPage,
}

impl<P: VirtPage> SlabCache<P> {
    /// 객체 배치를 검사하고 slab이 없는 빈 캐시를 만든다. 페이지는 첫 할당 때 확보한다.
    ///
    /// 객체 크기는 free list 노드를 담을 수 있도록 노드 크기 이상으로 올리고,
    /// 정렬은 노드 정렬 이상으로 올린 뒤 크기를 정렬의 배수로 맞춘다.
    pub fn new(object: Layout) -> Result<Self, SlabCacheInitError> {
        let page_size = Self::page_size();
        if !page_size.is_power_of_two() {
            return Err(SlabCacheInitError::InvalidPageSize);
        }

        let node = Layout::new::<FreeObject>();
        let header = Layout::new::<SlabHeader<P>>();
        let align = object.align().max(node.align());
        if align > page_size || header.align() > page_size {
            return Err(SlabCacheInitError::AlignmentTooLarge);
        }

        let size = object
            .size()
            .max(node.size())
            .checked_next_multiple_of(align)
            .ok_or(SlabCacheInitError::ObjectTooLarge)?;
        let object =
            Layout::from_size_align(size, align).map_err(|_| SlabCacheInitError::ObjectTooLarge)?;

        let first_offset = header
            .size()
            .checked_next_multiple_of(align)
            .ok_or(SlabCacheInitError::ObjectTooLarge)?;
        let objects_per_slab = page_size
            .checked_sub(first_offset)
            .map(|space| space / size)
            .filter(|&count| count > 0)
            .ok_or(SlabCacheInitError::ObjectTooLarge)?;

        Ok(Self {
            object,
            first_offset,
            objects_per_slab,
            partial: SlabList::new(),
            full: SlabList::new(),
            empty: SlabList::new(),
        })
    }

    /// 이 캐시가 실제로 돌려주는 객체 하나의 배치다. `new`에 전달한 배치보다 클 수 있다.
    pub fn object_layout(&self) -> Layout {
        self.object
    }

    /// slab 하나에 들어가는 객체 수다.
    pub fn objects_per_slab(&self) -> usize {
        self.objects_per_slab
    }

    /// 비어 있어 페이지 할당기에 반환할 수 있는 slab의 수다.
    pub fn empty_slab_count(&self) -> usize {
        self.empty.len
    }

    /// 객체 하나를 할당한다. 빈 자리가 없으면 페이지 하나로 새 slab을 만든다.
    ///
    /// 반환한 메모리는 초기화되어 있지 않다.
    /// 정렬 검사에 실패한 페이지를 돌려줄 수 있도록 `PageReclaimer`를 요구한다.
    ///
    /// # Safety
    /// 한 캐시에는 항상 같은 페이지 할당기를 전달해야 한다.
    pub unsafe fn allocate<A>(&mut self, pages: &mut A) -> Result<NonNull<u8>, SlabAllocError<A::Error>>
    where
        A: PageReclaimer<P::Size, Page = P>,
    {
        let slab = match self.partial.pop_front().or_else(|| self.empty.pop_front()) {
            Some(slab) => slab,
            None => self.grow(pages)?,
        };
        let slab_ptr = slab.as_ptr();

        // SAFETY: `slab`은 이 캐시가 만든 유효한 헤더이며 방금 리스트에서 떼어냈다.
        // 캐시가 `&mut self`로 독점 접근하며, 빈 객체는 사용자에게 나가지 않은 slab 안의 메모리다.
        unsafe {
            let Some(object) = (*slab_ptr).free else {
                // partial과 empty 리스트의 slab, 그리고 새로 만든 slab은 빈 객체가 하나 이상 있다.
                // 리스트 이동이 in_use와 함께 갱신되는 한 이 분기는 실행되지 않는다.
                unreachable!("slab in partial or empty list has no free object");
            };
            (*slab_ptr).free = (*object.as_ptr()).next;
            (*slab_ptr).in_use += 1;

            if (*slab_ptr).in_use == self.objects_per_slab {
                self.full.push_front(slab);
            } else {
                self.partial.push_front(slab);
            }
            Ok(object.cast())
        }
    }

    /// 객체를 캐시에 돌려준다. slab이 비게 되어도 페이지는 반환하지 않는다.
    ///
    /// # Safety
    /// `object`는 이 캐시의 `allocate`가 반환했고 아직 해제되지 않은 포인터여야 하며,
    /// 이 호출 이후 해당 객체에 대한 접근이 없어야 한다.
    pub unsafe fn deallocate(&mut self, object: NonNull<u8>) {
        // SAFETY: 호출자가 `object`가 이 캐시의 살아 있는 객체임을 보장한다.
        let slab = unsafe { self.slab_of(object) };
        let slab_ptr = slab.as_ptr();
        let object = object.cast::<FreeObject>();

        // SAFETY: `slab`은 이 캐시의 유효한 헤더이고 사용 중인 객체가 있으므로 full이나 partial에 속한다.
        // 객체 자리는 객체 정렬과 크기가 free list 노드를 담을 수 있게 정해져 있으며, 호출자가 더는 접근하지 않는다.
        unsafe {
            if (*slab_ptr).in_use == self.objects_per_slab {
                self.full.remove(slab);
            } else {
                self.partial.remove(slab);
            }

            object.write(FreeObject { next: (*slab_ptr).free });
            (*slab_ptr).free = Some(object);
            (*slab_ptr).in_use -= 1;

            if (*slab_ptr).in_use == 0 {
                self.empty.push_front(slab);
            } else {
                self.partial.push_front(slab);
            }
        }
    }

    /// empty slab을 `keep`개만 남기고 페이지 할당기에 반환한다. 반환한 slab 수를 돌려준다.
    ///
    /// 페이지 반환이 실패하면 해당 slab을 empty 리스트에 남겨 두고 오류를 반환한다.
    /// 그 전에 반환한 slab은 되돌리지 않는다.
    ///
    /// # Safety
    /// `pages`는 이 캐시의 `allocate`에 전달한 것과 같은 페이지 할당기여야 한다.
    pub unsafe fn release_empty<A>(&mut self, pages: &mut A, keep: usize) -> Result<usize, A::Error>
    where
        A: PageReclaimer<P::Size, Page = P>,
    {
        let mut released = 0;
        while self.empty.len > keep {
            let Some(slab) = self.empty.pop_front() else {
                break;
            };
            // SAFETY: `slab`은 이 캐시의 유효한 헤더다. 페이지를 반환하기 전에 값을 읽는다.
            let page = unsafe { (*slab.as_ptr()).page };
            // SAFETY: empty slab에는 사용 중인 객체가 없고 리스트에서 떼었으므로 이 페이지에 대한 접근이 더 없다.
            // 호출자 계약에 따라 `pages`는 이 페이지를 공급한 할당기이며, 캐시가 그 할당을 소유한다.
            if let Err(error) = unsafe { pages.deallocate(page) } {
                // SAFETY: 반환이 실패했으므로 페이지와 헤더는 그대로 유효하고, 어떤 리스트에도 속하지 않는다.
                unsafe { self.empty.push_front(slab) };
                return Err(error);
            }
            released += 1;
        }
        Ok(released)
    }

    fn page_size() -> usize {
        <P::Size as PageSize>::SIZE
    }

    /// 페이지 하나를 받아 새 slab을 만든다. 만든 slab은 어떤 리스트에도 속하지 않는다.
    fn grow<A>(&mut self, pages: &mut A) -> Result<NonNull<SlabHeader<P>>, SlabAllocError<A::Error>>
    where
        A: PageReclaimer<P::Size, Page = P>,
    {
        let page = pages.allocate().map_err(SlabAllocError::Page)?;
        let address: usize = page.start_address().into();
        let start = NonNull::new(core::ptr::with_exposed_provenance_mut::<u8>(address))
            .filter(|_| address.is_multiple_of(Self::page_size()));

        let Some(start) = start else {
            // SAFETY: 방금 받은 페이지로, 이 함수가 소유하며 아직 접근한 적이 없다.
            // 반환에 실패하면 페이지가 누수될 뿐이므로 결과를 무시한다.
            let _ = unsafe { pages.deallocate(page) };
            return Err(SlabAllocError::MisalignedPage);
        };

        // SAFETY: `PageAllocator` 계약에 따라 페이지 전체가 읽기·쓰기 가능하게 매핑되어 있고
        // 이 캐시가 독점한다. 시작 주소가 페이지 크기에 정렬되어 있음을 위에서 확인했다.
        // 직접 매핑 영역은 Rust 할당이 아니므로 노출된 출처(exposed provenance)로 포인터를 만든다.
        Ok(unsafe { self.init_slab(start, page) })
    }

    /// 새 페이지의 시작 주소에 헤더와 free list를 기록하고 헤더를 반환한다.
    ///
    /// # Safety
    /// `start`는 `P::Size` 크기에 정렬되어 있고, 그 페이지 전체를 독점적으로 읽고 쓸 수 있어야 한다.
    unsafe fn init_slab(&self, start: NonNull<u8>, page: P) -> NonNull<SlabHeader<P>> {
        let mut free = None;
        for index in (0..self.objects_per_slab).rev() {
            let offset = self.first_offset + index * self.object.size();
            // SAFETY: `new`에서 `first_offset + objects_per_slab * size <= page_size`를 확인했으므로
            // 객체 자리는 페이지 안에 있다. `first_offset`과 크기가 정렬의 배수이고 페이지 시작이 정렬되어 있으므로
            // 객체 자리는 free list 노드의 정렬을 만족한다.
            unsafe {
                let object = start.add(offset).cast::<FreeObject>();
                object.write(FreeObject { next: free });
                free = Some(object);
            }
        }

        let header = start.cast::<SlabHeader<P>>();
        // SAFETY: 헤더는 페이지 맨 앞에 들어가며(`new`에서 `first_offset >= header.size()`),
        // 페이지 시작은 헤더 정렬을 만족한다(`new`에서 `header.align() <= page_size`).
        unsafe {
            header.write(SlabHeader {
                page,
                free,
                in_use: 0,
                prev: None,
                next: None,
            });
        }
        header
    }

    /// 객체가 속한 slab의 헤더 주소를 구한다. 객체 주소를 페이지 크기로 내림한다.
    ///
    /// # Safety
    /// `object`는 이 캐시의 `allocate`가 반환한 포인터여야 한다.
    unsafe fn slab_of(&self, object: NonNull<u8>) -> NonNull<SlabHeader<P>> {
        let mask = !(Self::page_size() - 1);
        let header = object.as_ptr().map_addr(|address| address & mask);
        // SAFETY: 객체는 시작 주소가 널이 아닌 slab 페이지 안에 있으므로(`grow`에서 확인), 페이지 크기로
        // 내림한 주소는 그 slab의 시작이며 널이 아니다. `map_addr`는 객체 포인터의 출처를 유지한다.
        unsafe { NonNull::new_unchecked(header.cast()) }
    }
}
