//! Unsafe implementation contracts underlying the safe endpoint APIs.
use super::{
    Observer,
    utils::{add_mod, modulus},
};
use core::mem::MaybeUninit;

/// Raw observer implementation.
///
/// # Safety
/// All observer methods and overrides used by safe operations must describe the
/// actual storage and endpoint bounds. Slices must refer to that stable storage,
/// respect wrapping, and have exactly the requested length. A nonempty range
/// must have a nonempty first slice. Shared data views
/// require exclusive endpoint ownership or an exclusive borrow of the RB.
/// Capacity/cursor accessors and raw slice operations must not unwind for valid
/// ranges. They can be called between moving a value and publishing its removal.
pub unsafe trait RawObserver: Observer {
    /// Get slice between `start` and `end` indices.
    ///
    /// # Safety
    ///
    /// The caller must own the relevant slots for the entire borrow. The forward
    /// modular distance from start to end must be at most capacity.
    /// Slice must not overlap with any mutable slice existing at the same time.
    ///
    /// Non-`Sync` items must not be accessed from multiple threads at the same time.
    unsafe fn unsafe_slices(&self, start: usize, end: usize) -> (&[MaybeUninit<Self::Item>], &[MaybeUninit<Self::Item>]);

    /// Get mutable slice between `start` and `end` indices.
    ///
    /// # Safety
    ///
    /// The same bounds and ownership requirements as [`Self::unsafe_slices`] apply.
    /// No overlapping references may be accessed during the borrow.
    #[allow(clippy::mut_from_ref)]
    unsafe fn unsafe_slices_mut(&self, start: usize, end: usize) -> (&mut [MaybeUninit<Self::Item>], &mut [MaybeUninit<Self::Item>]);
}

/// Raw producer implementation.
///
/// # Safety
/// An exclusive borrow grants unique producer rights. The vacant range starts
/// at `write_index()` and ends one capacity past `read_index_for_vacancy()`
/// modulo twice the capacity. Every slot in that range must be available to the
/// endpoint. Publication must finish before returning or unwinding, including
/// when a notification panics. Safe Producer overrides must honor their
/// documented range, initialization, and transfer postconditions as well.
pub unsafe trait RawProducer: RawObserver {
    /// Recover cached state after a deferred borrow has ended or been forgotten.
    /// # Safety
    /// Caller has exclusive producer access and no active deferred producer.
    unsafe fn prepare_write(&mut self) {}

    /// Publish the new write index.
    ///
    /// # Safety
    /// The caller must own the producer. Advance only over newly initialized
    /// slots within this endpoint's acquired vacant range, ending all mutable
    /// access to them before publication. The new
    /// index must be below twice the capacity.
    unsafe fn set_write_index(&self, value: usize);

    /// Moves `write` pointer by `count` places forward.
    ///
    /// # Safety
    ///
    /// First `count` items in free space must be initialized.
    ///
    /// Must not be called concurrently.
    unsafe fn advance_write_index(&self, count: usize) {
        unsafe { self.set_write_index(add_mod(self.write_index(), count, modulus(self))) };
    }
}

/// Raw consumer implementation.
///
/// # Safety
/// An exclusive borrow grants unique consumer rights. After prepare_read, its
/// bounds designate initialized, exclusively readable items. Release must finish
/// before returning or unwinding. Safe Consumer overrides must honor their
/// documented range, initialization, and transfer postconditions as well.
pub unsafe trait RawConsumer: RawObserver {
    /// Publish the new read index.
    ///
    /// # Safety
    /// The caller must own the consumer. Advance only over items already moved
    /// out or destroyed within this endpoint's acquired occupied range, ending
    /// all access to their slots before release.
    /// The new index must be below twice the capacity.
    unsafe fn set_read_index(&self, value: usize);

    /// Moves `read` pointer by `count` places forward.
    ///
    /// # Safety
    ///
    /// First `count` items in occupied memory must be moved out or dropped.
    ///
    /// Must not be called concurrently.
    unsafe fn advance_read_index(&self, count: usize) {
        unsafe { self.set_read_index(add_mod(self.read_index(), count, modulus(self))) };
    }

    /// Provides a direct mutable access to the ring buffer occupied memory.
    ///
    /// Same as [`crate::traits::Consumer::occupied_slices`].
    ///
    /// # Safety
    ///
    /// When some item is replaced with uninitialized value then it must not be read anymore.
    unsafe fn occupied_slices_mut(&mut self) -> (&mut [MaybeUninit<Self::Item>], &mut [MaybeUninit<Self::Item>]) {
        unsafe {
            self.prepare_read();
            self.unsafe_slices_mut(self.read_index(), self.write_index())
        }
    }

    /// Recover an abandoned reservation before ordinary data access.
    /// # Safety
    /// Caller has exclusive consumer access and no active deferred consumer.
    unsafe fn prepare_read(&mut self) {}
}

/// Raw ringbuffer implementation.
///
/// # Safety
/// Ownership flags must prevent duplicate endpoint acquisition, unless tracking
/// is disabled. Claim/release setters are bookkeeping only and must not panic or
/// run user code. Notifications occur separately after ownership is consistent.
/// A mutable borrow of a ring buffer grants both roles exclusively, including
/// when a forgotten borrowed endpoint has left its ownership flag set.
/// For valid cursors, `slot_mut` must refer to the first slot of the corresponding
/// one-item range in `unsafe_slices_mut`.
pub unsafe trait RawRingBuffer: RawProducer + RawConsumer {
    /// Access one slot by its logical cursor.
    ///
    /// # Safety
    /// The cursor must be below twice the capacity. The caller must exclusively
    /// own the slot for the entire borrow, as for [`RawObserver::unsafe_slices_mut`].
    #[allow(clippy::mut_from_ref)]
    unsafe fn slot_mut(&self, index: usize) -> &mut MaybeUninit<Self::Item> {
        unsafe { self.unsafe_slices_mut(index, index + 1).0.get_unchecked_mut(0) }
    }

    /// Tell whether read end of the ring buffer is held by consumer or not.
    ///
    /// Returns old value.
    ///
    /// # Safety
    ///
    /// Must not be set to `false` while consumer exists.
    unsafe fn hold_read(&self, flag: bool) -> bool;
    /// Tell whether write end of the ring buffer is held by producer or not.
    ///
    /// Returns old value.
    ///
    /// # Safety
    ///
    /// Must not be set to `false` while producer exists.
    unsafe fn hold_write(&self, flag: bool) -> bool;

    /// # Safety
    /// Caller holds the consumer and transfers ownership of initialized slots.
    unsafe fn set_read_claimed(&self, value: usize);
    /// # Safety
    /// Caller holds the consumer and has finished accessing released slots.
    unsafe fn set_read_released(&self, value: usize);
    fn tracking_enabled(&self) -> bool {
        true
    }
    fn notify_read(&self) {}
    fn notify_write(&self) {}
}
