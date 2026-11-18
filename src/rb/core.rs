use super::{
    macros::rb_impl_init,
    utils::{assert_capacity, ranges},
};
#[cfg(feature = "alloc")]
use crate::traits::Split;
use crate::{indices::Indices, markers::Markers};
use crate::{
    storage::Storage,
    traits::{
        EndpointPolicy, Observer, RingBuffer, SplitRef,
        consumer::{Consumer, impl_consumer_traits},
        producer::{Producer, impl_producer_traits},
    },
};
use core::{
    mem::{ManuallyDrop, MaybeUninit},
    num::NonZeroUsize,
    ptr,
};

#[cfg(feature = "alloc")]
use {crate::alias::Arc, alloc::boxed::Box};

/// Ring buffer with independently selected storage, indices, and markers.
/// Storage is last so inline arrays can be coerced to dynamically sized slices.
pub struct Rb<S: Storage + ?Sized, I: Indices, M: Markers> {
    indices: I,
    markers: M,
    storage: S,
}

impl<S: Storage, I: Indices, M: Markers> Rb<S, I, M> {
    /// Change marker policy while owning the RB exclusively. This does not allocate.
    pub fn with_markers<N: Markers>(self, markers: N) -> Rb<S, I, N> {
        let mut this = ManuallyDrop::new(self);
        unsafe {
            let result = Rb {
                storage: ptr::read(&this.storage),
                indices: ptr::read(&this.indices),
                markers,
            };
            ptr::drop_in_place(&mut this.markers);
            result
        }
    }

    /// Construct an empty buffer from caller-provided uninitialized storage.
    pub fn try_from_storage(storage: S) -> Result<Self, (crate::CapacityError, S)> {
        if let Err(error) = crate::CapacityError::check(storage.len()) {
            return Err((error, storage));
        }
        Ok(unsafe { Self::from_raw_parts(storage, 0, 0) })
    }

    /// Constructs ring buffer from storage and indices.
    ///
    /// Panics if the storage is empty or its length exceeds `usize::MAX / 2`.
    ///
    /// # Safety
    ///
    /// The items in storage inside `read..write` range must be initialized, items outside this range must be uninitialized.
    /// `read` and `write` positions must be valid (see implementation details).
    pub unsafe fn from_raw_parts(storage: S, read: usize, write: usize) -> Self {
        unsafe { Self::from_raw_state(storage, read, read, write) }
    }

    /// Reconstruct all three cursors, including an abandoned consumer claim.
    /// # Safety
    /// The cursors must satisfy the modular ownership invariant. Only
    /// `[claimed, published)` is owned by this RB and must contain live items.
    /// `[released, claimed)` is abandoned and will never be inspected or dropped.
    /// No endpoint or data view may still access the storage.
    pub unsafe fn from_raw_state(storage: S, released: usize, claimed: usize, published: usize) -> Self {
        assert_capacity(storage.len());
        Self {
            storage,
            indices: I::new(released, claimed, published),
            markers: M::default(),
        }
    }
    /// Destructure into storage, released, claimed, and published cursor values.
    ///
    /// # Safety
    ///
    /// Initialized contents of the storage must be properly dropped.
    pub unsafe fn into_raw_parts(self) -> (S, usize, usize, usize) {
        let mut this = ManuallyDrop::new(self);
        let result = (
            unsafe { ptr::read(&this.storage) },
            this.read_released_index(),
            this.read_claimed_index(),
            this.write_index(),
        );
        unsafe {
            ptr::drop_in_place(&mut this.indices);
            ptr::drop_in_place(&mut this.markers);
        }
        result
    }
}

impl<S: Storage + ?Sized, I: Indices, M: Markers> Rb<S, I, M> {
    pub fn markers(&self) -> &M {
        &self.markers
    }
}

impl<S: Storage + ?Sized, I: Indices, M: Markers> Observer for Rb<S, I, M> {
    type Item = S::Item;

    #[inline]
    fn capacity(&self) -> NonZeroUsize {
        unsafe { NonZeroUsize::new_unchecked(self.storage.len()) }
    }

    #[inline]
    fn read_index(&self) -> usize {
        self.indices.read_claimed()
    }
    fn read_released_index(&self) -> usize {
        self.indices.read_released()
    }
    fn read_claimed_index(&self) -> usize {
        self.indices.read_claimed()
    }

    #[inline]
    fn write_index(&self) -> usize {
        self.indices.write_published()
    }
}

impl<S: Storage + ?Sized, I: Indices, M: crate::markers::TrackedMarkers> crate::traits::Presence for Rb<S, I, M> {
    #[inline]
    fn read_is_held(&self) -> bool {
        self.markers.read_is_held()
    }
    #[inline]
    fn write_is_held(&self) -> bool {
        self.markers.write_is_held()
    }
}

unsafe impl<S: Storage + ?Sized, I: Indices, M: Markers> crate::traits::RawObserver for Rb<S, I, M> {
    unsafe fn unsafe_slices(&self, start: usize, end: usize) -> (&[MaybeUninit<S::Item>], &[MaybeUninit<S::Item>]) {
        let (first, second) = ranges(self.capacity(), start, end);
        unsafe { (self.storage.slice(first), self.storage.slice(second)) }
    }
    unsafe fn unsafe_slices_mut(&self, start: usize, end: usize) -> (&mut [MaybeUninit<S::Item>], &mut [MaybeUninit<S::Item>]) {
        let (first, second) = ranges(self.capacity(), start, end);
        unsafe { (self.storage.slice_mut(first), self.storage.slice_mut(second)) }
    }
}

impl<S: Storage + ?Sized, I: Indices, M: Markers> Producer for Rb<S, I, M> {}

unsafe impl<S: Storage + ?Sized, I: Indices, M: Markers> crate::traits::RawProducer for Rb<S, I, M> {
    #[inline]
    unsafe fn set_write_index(&self, value: usize) {
        unsafe { self.indices.set_write_published(value) };
        self.markers.notify_write();
    }
}

impl<S: Storage + ?Sized, I: Indices, M: Markers> Consumer for Rb<S, I, M> {}

unsafe impl<S: Storage + ?Sized, I: Indices, M: Markers> crate::traits::RawConsumer for Rb<S, I, M> {
    unsafe fn prepare_read(&mut self) {
        unsafe { self.indices.set_read_released(self.indices.read_claimed()) };
    }

    #[inline]
    unsafe fn set_read_index(&self, value: usize) {
        unsafe {
            self.indices.set_read_claimed(value);
            self.indices.set_read_released(value);
        }
        self.markers.notify_read();
    }
}

impl<S: Storage + ?Sized, I: Indices, M: Markers> RingBuffer for Rb<S, I, M> {}

unsafe impl<S: Storage + ?Sized, I: Indices, M: Markers> crate::traits::RawRingBuffer for Rb<S, I, M> {
    #[inline]
    unsafe fn slot_mut(&self, index: usize) -> &mut MaybeUninit<S::Item> {
        let capacity = self.capacity().get();
        let slot = if capacity.is_power_of_two() {
            index & (capacity - 1)
        } else if index < capacity {
            index
        } else {
            index - capacity
        };
        // Both laps of the cursor address the same allocation.
        unsafe { &mut *self.storage.as_mut_ptr().add(slot) }
    }

    fn tracking_enabled(&self) -> bool {
        M::TRACKED
    }
    fn notify_read(&self) {
        self.markers.notify_read();
    }
    fn notify_write(&self) {
        self.markers.notify_write();
    }

    unsafe fn set_read_claimed(&self, value: usize) {
        unsafe { self.indices.set_read_claimed(value) };
    }
    unsafe fn set_read_released(&self, value: usize) {
        unsafe { self.indices.set_read_released(value) };
    }
    #[inline]
    unsafe fn hold_read(&self, flag: bool) -> bool {
        unsafe { self.markers.hold_read(flag) }
    }
    #[inline]
    unsafe fn hold_write(&self, flag: bool) -> bool {
        unsafe { self.markers.hold_write(flag) }
    }
}

impl<S: Storage + ?Sized, I: Indices, M: Markers> Drop for Rb<S, I, M> {
    fn drop(&mut self) {
        // Only this range belongs to the RB; abandoned claims may contain moved values.
        self.clear();
    }
}

#[cfg(feature = "alloc")]
impl<S: Storage, I: Indices, M: EndpointPolicy<S, I>> Split for Rb<S, I, M> {
    type Prod = M::Prod<Arc<Self>>;
    type Cons = M::Cons<Arc<Self>>;

    fn split(self) -> (Self::Prod, Self::Cons) {
        M::wrap_pair(unsafe { crate::endpoint::split_unchecked(Arc::new(self)) })
    }
}
#[cfg(feature = "alloc")]
impl<S: Storage + ?Sized, I: Indices, M: EndpointPolicy<S, I>> Split for Arc<Rb<S, I, M>> {
    type Prod = M::Prod<Self>;
    type Cons = M::Cons<Self>;

    fn split(self) -> (Self::Prod, Self::Cons) {
        M::wrap_pair(crate::endpoint::try_split(self).unwrap_or_else(|_| panic!("endpoint already held or tracking disabled")))
    }
}
#[cfg(feature = "alloc")]
impl<S: Storage + ?Sized, I: Indices, M: EndpointPolicy<S, I>> Split for alloc::rc::Rc<Rb<S, I, M>> {
    type Prod = M::Prod<Self>;
    type Cons = M::Cons<Self>;

    fn split(self) -> (Self::Prod, Self::Cons) {
        M::wrap_pair(crate::endpoint::try_split(self).unwrap_or_else(|_| panic!("endpoint already held or tracking disabled")))
    }
}
#[cfg(feature = "alloc")]
impl<S: Storage + ?Sized, I: Indices, M: EndpointPolicy<S, I>> Split for Box<Rb<S, I, M>> {
    type Prod = M::Prod<Arc<Rb<S, I, M>>>;
    type Cons = M::Cons<Arc<Rb<S, I, M>>>;

    fn split(self) -> (Self::Prod, Self::Cons) {
        M::wrap_pair(unsafe { crate::endpoint::split_unchecked(Arc::<Rb<S, I, M>>::from(self)) })
    }
}
impl<S: Storage + ?Sized, I: Indices, M: EndpointPolicy<S, I>> SplitRef for Rb<S, I, M> {
    type RefProd<'a>
        = M::Prod<&'a Self>
    where
        Self: 'a;
    type RefCons<'a>
        = M::Cons<&'a Self>
    where
        Self: 'a;

    fn split_ref(&mut self) -> (Self::RefProd<'_>, Self::RefCons<'_>) {
        M::wrap_pair(unsafe { crate::endpoint::split_unchecked(&*self) })
    }
}

rb_impl_init!(Rb, I: Indices, M: Markers);

impl_producer_traits!(Rb<S: Storage, I: Indices, M: Markers>);
impl_consumer_traits!(Rb<S: Storage, I: Indices, M: Markers>);

impl<S: Storage + ?Sized, I: Indices, M: Markers> AsRef<Self> for Rb<S, I, M> {
    fn as_ref(&self) -> &Self {
        self
    }
}
impl<S: Storage + ?Sized, I: Indices, M: Markers> AsMut<Self> for Rb<S, I, M> {
    fn as_mut(&mut self) -> &mut Self {
        self
    }
}

#[allow(unused_imports)]
use crate::traits::{RawConsumer, RawObserver, RawProducer, RawRingBuffer};

#[allow(unused_imports)]
use crate::traits::Presence;

// SAFETY: owned and mutable access both refer to this buffer and its storage.
unsafe impl<S: Storage + ?Sized, I: Indices, M: Markers> super::RbHandle for Rb<S, I, M> {
    type Rb = Self;
    fn rb(&self) -> &Self {
        self
    }
}
unsafe impl<S: Storage + ?Sized, I: Indices, M: Markers> super::RbMut for Rb<S, I, M> {
    fn rb_mut(&mut self) -> &mut Self {
        self
    }
}

crate::impl_ring_buffer_methods!(Rb<S, I, M>, [S: Storage + ?Sized, I: Indices, M: Markers]);
