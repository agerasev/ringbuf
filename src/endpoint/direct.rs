//! Direct implementation.
//!
//! All changes are synchronized with the ring buffer immediately.

#[allow(deprecated)]
use super::frozen::Frozen;
use super::{cached::Cached, traits::Endpoint};
use crate::{
    rb::RbHandle,
    traits::{
        Observer,
        consumer::{Consumer, impl_consumer_traits},
        producer::{Producer, impl_producer_traits},
    },
};
use core::{
    marker::PhantomData,
    mem::{ManuallyDrop, MaybeUninit},
    num::NonZeroUsize,
    ptr,
};

/// Direct wrapper of a ring buffer.
pub struct Direct<R: RbHandle, const P: bool, const C: bool> {
    rb: R,
    active: bool,
    item: PhantomData<<R::Rb as Observer>::Item>,
}

/// Observer of a ring buffer.
pub type Obs<R> = Direct<R, false, false>;
/// Producer of a ring buffer.
pub type Prod<R> = Direct<R, true, false>;
/// Consumer of a ring buffer.
pub type Cons<R> = Direct<R, false, true>;

impl<R: RbHandle + Clone> Clone for Obs<R> {
    fn clone(&self) -> Self {
        Self {
            rb: self.rb.clone(),
            active: true,
            item: PhantomData,
        }
    }
}

impl<R: RbHandle, const P: bool, const C: bool> Direct<R, P, C> {
    /// Create a new ring buffer direct wrapper.
    ///
    /// Panics if wrapper with matching rights already exists.
    pub fn new(rb: R) -> Self {
        Self::try_new(rb).unwrap_or_else(|_| panic!("endpoint is held or ownership tracking is disabled"))
    }

    /// Acquire endpoint rights, returning the handle on an ownership conflict.
    pub fn try_new(rb: R) -> Result<Self, (super::AcquireError, R)> {
        if (P || C) && !rb.rb().tracking_enabled() {
            return Err((super::AcquireError::Untracked, rb));
        }
        if P && unsafe { rb.rb().hold_write(true) } {
            return Err((super::AcquireError::ProducerHeld, rb));
        }
        if C && unsafe { rb.rb().hold_read(true) } {
            if P {
                unsafe { rb.rb().hold_write(false) };
                rb.rb().notify_write();
            }
            return Err((super::AcquireError::ConsumerHeld, rb));
        }
        Ok(Self {
            rb,
            active: true,
            item: PhantomData,
        })
    }

    /// Acquire endpoint rights without checking their prior state.
    /// # Safety
    /// No other endpoint or data view may hold any of the requested rights.
    /// A forgotten endpoint's stale marker may be replaced after exclusive access.
    pub unsafe fn new_unchecked(rb: R) -> Self {
        if P {
            unsafe { rb.rb().hold_write(true) };
        }
        if C {
            unsafe { rb.rb().hold_read(true) };
        }
        Self {
            rb,
            active: true,
            item: PhantomData,
        }
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Get ring buffer observer.
    pub fn observe(&self) -> Obs<R>
    where
        R: Clone,
    {
        Obs {
            rb: self.rb.clone(),
            active: true,
            item: PhantomData,
        }
    }

    /// Compatibility spelling for conversion to a deferred endpoint.
    #[deprecated(note = "use into_deferred")]
    #[allow(deprecated)]
    pub fn freeze(self) -> Frozen<R, P, C> {
        assert!(self.is_active(), "endpoint is closed");
        let base = Cached::from_direct(self);
        unsafe { super::Deferred::from_endpoint(base) }
    }

    /// Release this endpoint's rights. Further data operations return empty/full.
    /// Calling close repeatedly is harmless.
    pub fn close(&mut self) {
        if !self.active {
            return;
        }
        self.active = false;
        if P {
            unsafe { self.rb().hold_write(false) };
        }
        if C {
            unsafe { self.rb().hold_read(false) };
        }
        if P {
            self.rb().notify_write();
        }
        if C {
            self.rb().notify_read();
        }
    }
}

unsafe impl<R: RbHandle, const P: bool, const C: bool> Endpoint for Direct<R, P, C> {
    type Handle = R;
    fn rb_handle(&self) -> &R {
        &self.rb
    }
    fn into_rb_handle(mut self) -> R {
        unsafe {
            self.close();
            let this = ManuallyDrop::new(self);
            ptr::read(&this.rb)
        }
    }
}

impl<R: RbHandle, const P: bool, const C: bool> AsRef<Self> for Direct<R, P, C> {
    fn as_ref(&self) -> &Self {
        self
    }
}
impl<R: RbHandle, const P: bool, const C: bool> AsMut<Self> for Direct<R, P, C> {
    fn as_mut(&mut self) -> &mut Self {
        self
    }
}

impl<R: RbHandle, const P: bool, const C: bool> Observer for Direct<R, P, C> {
    type Item = <R::Rb as Observer>::Item;

    #[inline]
    fn capacity(&self) -> NonZeroUsize {
        self.rb().capacity()
    }
    #[inline]
    fn read_index(&self) -> usize {
        if self.active { self.rb().read_index() } else { 0 }
    }
    fn read_released_index(&self) -> usize {
        self.rb().read_released_index()
    }
    fn read_claimed_index(&self) -> usize {
        self.rb().read_claimed_index()
    }
    fn read_index_for_vacancy(&self) -> usize {
        if self.active { self.rb().read_released_index() } else { 0 }
    }
    fn retained_len(&self) -> usize {
        self.rb().retained_len()
    }
    fn queued_len(&self) -> usize {
        self.rb().queued_len()
    }
    #[inline]
    fn write_index(&self) -> usize {
        if self.active {
            self.rb().write_index()
        } else if P {
            self.capacity().get()
        } else {
            0
        }
    }
}

impl<R: RbHandle, const P: bool, const C: bool> crate::traits::Presence for Direct<R, P, C>
where
    R::Rb: crate::traits::Presence,
{
    #[inline]
    fn read_is_held(&self) -> bool {
        self.rb().read_is_held()
    }
    #[inline]
    fn write_is_held(&self) -> bool {
        self.rb().write_is_held()
    }
}

unsafe impl<R: RbHandle, const P: bool, const C: bool> crate::traits::RawObserver for Direct<R, P, C> {
    #[inline]
    unsafe fn unsafe_slices(&self, start: usize, end: usize) -> (&[MaybeUninit<Self::Item>], &[MaybeUninit<Self::Item>]) {
        unsafe { self.rb().unsafe_slices(start, end) }
    }
    #[inline]
    unsafe fn unsafe_slices_mut(&self, start: usize, end: usize) -> (&mut [MaybeUninit<Self::Item>], &mut [MaybeUninit<Self::Item>]) {
        unsafe { self.rb().unsafe_slices_mut(start, end) }
    }
}

#[inline]
pub(super) fn next_index(index: usize, capacity: NonZeroUsize) -> usize {
    // Valid cursors are below twice the capacity, which fits in usize.
    let next = index + 1;
    if next == 2 * capacity.get() { 0 } else { next }
}

impl<R: RbHandle> Producer for Prod<R> {
    fn try_push(&mut self, elem: Self::Item) -> Result<(), Self::Item> {
        if !self.active {
            return Err(elem);
        }
        let rb = self.rb();
        let capacity = rb.capacity();
        let write = rb.write_index();
        if write.abs_diff(rb.read_released_index()) == capacity.get() {
            return Err(elem);
        }
        let next = next_index(write, capacity);
        // The released cursor guarantees this slot is vacant until we publish it.
        unsafe {
            rb.slot_mut(write).write(elem);
            rb.set_write_index(next);
        }
        Ok(())
    }
}

unsafe impl<R: RbHandle> crate::traits::RawProducer for Prod<R> {
    #[inline]
    unsafe fn set_write_index(&self, value: usize) {
        if self.active {
            unsafe { self.rb().set_write_index(value) }
        }
    }
}

impl<R: RbHandle> Cons<R> {
    // An active consumer owns both read cursors, including any abandoned claim.
    fn recover_read_index(&mut self) -> usize {
        let rb = self.rb();
        let claimed = rb.read_claimed_index();
        if claimed != rb.read_released_index() {
            unsafe { rb.set_read_released(claimed) };
            rb.notify_read();
        }
        claimed
    }
}

impl<R: RbHandle> Consumer for Cons<R> {
    fn try_pop(&mut self) -> Option<Self::Item> {
        if !self.active {
            return None;
        }
        let read = self.recover_read_index();
        let rb = self.rb();
        if read == rb.write_index() {
            return None;
        }
        let next = next_index(read, rb.capacity());
        // The producer has published this slot and cannot reuse it until release.
        unsafe {
            let item = rb.slot_mut(read).assume_init_read();
            rb.set_read_index(next);
            Some(item)
        }
    }
}

unsafe impl<R: RbHandle> crate::traits::RawConsumer for Cons<R> {
    unsafe fn prepare_read(&mut self) {
        if self.active {
            self.recover_read_index();
        }
    }

    #[inline]
    unsafe fn set_read_index(&self, value: usize) {
        if self.active {
            unsafe { self.rb().set_read_index(value) }
        }
    }
}

impl<R: RbHandle, const P: bool, const C: bool> Drop for Direct<R, P, C> {
    fn drop(&mut self) {
        self.close();
    }
}

impl_producer_traits!(Prod<R: RbHandle>);
impl_consumer_traits!(Cons<R: RbHandle>);

#[allow(unused_imports)]
use crate::traits::{RawConsumer, RawObserver, RawProducer, RawRingBuffer};

#[allow(unused_imports)]
use crate::traits::Presence;

impl<R: RbHandle> Direct<R, true, false> {
    /// Defer publication and acquisition until explicitly synchronized.
    pub fn into_deferred(self) -> super::DeferredProd<Self> {
        assert!(self.is_active(), "endpoint is closed");
        unsafe { super::Deferred::from_endpoint(self) }
    }
    /// Temporarily defer this endpoint. Drop commits; forgetting may leak items.
    pub fn defer(&mut self) -> super::DeferredProd<&mut Self>
    where
        R: Clone,
    {
        assert!(self.is_active(), "endpoint is closed");
        unsafe { super::Deferred::from_endpoint(self) }
    }
}

impl<R: RbHandle> Direct<R, false, true> {
    /// Defer publication and acquisition until explicitly synchronized.
    pub fn into_deferred(self) -> super::DeferredCons<Self> {
        assert!(self.is_active(), "endpoint is closed");
        unsafe { super::Deferred::from_endpoint(self) }
    }
    /// Temporarily defer this endpoint. Drop commits; forgetting may leak items.
    pub fn defer(&mut self) -> super::DeferredCons<&mut Self>
    where
        R: Clone,
    {
        assert!(self.is_active(), "endpoint is closed");
        unsafe { super::Deferred::from_endpoint(self) }
    }
}

// SAFETY: observers expose only metadata through safe shared access.
// Producer/consumer endpoints retain the stricter Item: Sync auto-trait bound.
unsafe impl<R: RbHandle + Sync> Sync for Obs<R> {}

// SAFETY: the handle is Sync, and all shared data views contain Sync items.
unsafe impl<R: RbHandle + Sync> Sync for Prod<R> where <R::Rb as Observer>::Item: Sync {}
// SAFETY: the handle is Sync, and all shared data views contain Sync items.
unsafe impl<R: RbHandle + Sync> Sync for Cons<R> where <R::Rb as Observer>::Item: Sync {}
// SAFETY: both roles use the same Sync handle and Sync items.
unsafe impl<R: RbHandle + Sync> Sync for Direct<R, true, true> where <R::Rb as Observer>::Item: Sync {}
