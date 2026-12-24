use super::{
    Observer,
    consumer::{Consumer, DelegateConsumer},
    producer::{DelegateProducer, Producer},
};

/// An abstract ring buffer that exclusively owns its data.
pub trait RingBuffer: Observer + Consumer + Producer + crate::traits::RawRingBuffer {
    /// Borrow this buffer through the exclusive endpoint adapter.
    fn as_exclusive(&mut self) -> crate::rb::Exclusive<&mut Self> {
        crate::rb::Exclusive::new(self)
    }

    /// Pushes an item to the ring buffer overwriting the least recent item if the buffer is full.
    ///
    /// Returns overwritten item if overwriting took place.
    fn push_overwrite(&mut self, elem: Self::Item) -> Option<Self::Item> {
        unsafe { self.prepare_read() };
        let ret = if self.is_full() { self.try_pop() } else { None };
        let _ = self.try_push(elem);
        ret
    }

    /// Appends items from an iterator to the ring buffer.
    ///
    /// *This method consumes iterator until its end.*
    /// Exactly last `min(iter.len(), capacity)` items from the iterator will be stored in the ring buffer.
    fn push_iter_overwrite<I: Iterator<Item = Self::Item>>(&mut self, iter: I) {
        for elem in iter {
            self.push_overwrite(elem);
        }
    }

    /// Appends items from slice to the ring buffer overwriting existing items in the ring buffer.
    ///
    /// If the slice length is greater than ring buffer capacity then only last `capacity` items from slice will be stored in the buffer.
    fn push_slice_overwrite(&mut self, elems: &[Self::Item])
    where
        Self::Item: Copy,
    {
        unsafe { self.prepare_read() };
        let elems = &elems[elems.len().saturating_sub(self.capacity().get())..];
        let evicted = elems.len().saturating_sub(self.vacant_len());
        if evicted != 0 {
            self.skip(evicted);
        }
        self.push_slice(elems);
    }
}

/// Trait used for delegating owning ring buffer methods.
///
/// # Safety
/// Delegation must preserve the base buffer's storage, cursor state, and endpoint ownership throughout every operation.
pub unsafe trait DelegateRingBuffer: DelegateProducer + DelegateConsumer
where
    Self::Base: RingBuffer,
{
}

impl<D: DelegateRingBuffer> RingBuffer for D
where
    D::Base: RingBuffer,
{
    #[inline]
    fn push_overwrite(&mut self, elem: Self::Item) -> Option<Self::Item> {
        self.base_mut().push_overwrite(elem)
    }

    #[inline]
    fn push_iter_overwrite<I: Iterator<Item = Self::Item>>(&mut self, iter: I) {
        self.base_mut().push_iter_overwrite(iter)
    }

    #[inline]
    fn push_slice_overwrite(&mut self, elems: &[Self::Item])
    where
        Self::Item: Copy,
    {
        self.base_mut().push_slice_overwrite(elems)
    }
}

unsafe impl<D: DelegateRingBuffer> crate::traits::RawRingBuffer for D
where
    D::Base: RingBuffer,
{
    #[inline]
    unsafe fn slot_mut(&self, index: usize) -> &mut core::mem::MaybeUninit<Self::Item> {
        unsafe { self.base().slot_mut(index) }
    }

    fn tracking_enabled(&self) -> bool {
        self.base().tracking_enabled()
    }
    fn notify_read(&self) {
        self.base().notify_read()
    }
    fn notify_write(&self) {
        self.base().notify_write()
    }

    unsafe fn set_read_claimed(&self, value: usize) {
        unsafe { self.base().set_read_claimed(value) };
    }
    unsafe fn set_read_released(&self, value: usize) {
        unsafe { self.base().set_read_released(value) };
    }

    unsafe fn hold_read(&self, flag: bool) -> bool {
        unsafe { self.base().hold_read(flag) }
    }
    unsafe fn hold_write(&self, flag: bool) -> bool {
        unsafe { self.base().hold_write(flag) }
    }
}

#[allow(unused_imports)]
use crate::traits::{RawConsumer, RawObserver, RawProducer, RawRingBuffer};
