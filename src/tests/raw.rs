use crate::{
    StaticRb,
    traits::{consumer::DelegateConsumer, observer::DelegateObserver, producer::DelegateProducer, ring_buffer::DelegateRingBuffer, *},
    wrap::{Cons, Prod},
};

struct Wrapper<B>(B);
impl<B> Based for Wrapper<B> {
    type Base = B;
    fn base(&self) -> &B {
        &self.0
    }
    fn base_mut(&mut self) -> &mut B {
        &mut self.0
    }
}
// SAFETY: each wrapper owns its base and forwards every access to the same object.
unsafe impl<B: RawObserver> DelegateObserver for Wrapper<B> {}
unsafe impl<B: Consumer> DelegateConsumer for Wrapper<B> {}
unsafe impl<B: Producer> DelegateProducer for Wrapper<B> {}
unsafe impl<B: RingBuffer> DelegateRingBuffer for Wrapper<B> {}

impl<B> AsRef<Self> for Wrapper<B> {
    fn as_ref(&self) -> &Self {
        panic!("a borrowed handle must not rely on a user-defined AsRef")
    }
}

#[test]
fn custom_delegation_preserves_endpoint_access() {
    let mut rb = StaticRb::<u8, 2>::default();
    let (producer, consumer) = rb.split_ref();
    let mut producer = Wrapper(producer);
    let mut consumer = Wrapper(consumer);
    producer.try_push(7).unwrap();
    assert_eq!(consumer.first(), Some(&7));
    assert_eq!(consumer.try_pop(), Some(7));
    assert!(consumer.is_empty());
}

#[test]
fn borrowed_handle_uses_referenced_buffer() {
    let rb = Wrapper(StaticRb::<u8, 2>::default());
    assert!(core::ptr::eq(crate::RbHandle::rb(&&rb), &rb));
    let mut producer = Prod::new(&rb);
    let mut consumer = Cons::new(&rb);
    producer.try_push(7).unwrap();
    assert_eq!(rb.occupied_len(), 1);
    assert_eq!(consumer.try_pop(), Some(7));
}

impl<B> AsMut<Self> for Wrapper<B> {
    fn as_mut(&mut self) -> &mut Self {
        panic!("a mutable handle must not rely on a user-defined AsMut")
    }
}

#[test]
fn mutable_handle_uses_referenced_buffer() {
    use crate::rb::Exclusive;
    fn exercise<B: RingBuffer<Item = u8>>(rb: &mut B) {
        let mut exclusive = Exclusive::new(rb);
        exclusive.try_push(7).unwrap();
        assert_eq!(exclusive.rb_mut().try_pop(), Some(7));
        exclusive.into_inner().try_push(8).unwrap();
    }
    let mut rb = Wrapper(StaticRb::<u8, 2>::default());
    exercise(&mut rb);
    assert_eq!(rb.try_pop(), Some(8));
}

#[test]
fn untracked_buffer_stays_untracked_through_delegation() {
    use crate::{DirectCons, DirectProd, Rb, endpoint::AcquireError, indices::LocalIndices, markers::NoMarkers, storage::Array};
    let rb = Wrapper(Rb::<Array<u8, 2>, LocalIndices, NoMarkers>::default());
    assert!(matches!(DirectCons::try_new(&rb), Err((AcquireError::Untracked, _))));
    assert!(matches!(DirectProd::try_new(&rb), Err((AcquireError::Untracked, _))));
}

#[test]
fn exact_array_rejects_a_short_peek_without_consuming() {
    use core::mem::MaybeUninit;
    // A consumer that copies at most one item per peek.
    struct SinglePeek<C>(C);
    impl<C> Delegate for SinglePeek<C> {
        type Base = C;
        fn base(&self) -> &C {
            &self.0
        }
        fn base_mut(&mut self) -> &mut C {
            &mut self.0
        }
    }
    // SAFETY: the wrapper owns the consumer and forwards its bounds and cursor updates.
    unsafe impl<C: Consumer> DelegateObserver for SinglePeek<C> {}
    unsafe impl<C: Consumer> RawConsumer for SinglePeek<C> {
        unsafe fn prepare_read(&mut self) {
            unsafe { self.0.prepare_read() }
        }
        unsafe fn set_read_index(&self, value: usize) {
            unsafe { self.0.set_read_index(value) }
        }
    }
    impl<C: Consumer> Consumer for SinglePeek<C> {
        fn peek_slice_uninit(&mut self, slots: &mut [MaybeUninit<Self::Item>]) -> usize {
            let len = slots.len().min(1);
            self.0.peek_slice_uninit(&mut slots[..len])
        }
    }
    let mut rb = StaticRb::from([(), ()]);
    let (_, c) = rb.split_ref();
    let mut consumer = SinglePeek(c);
    assert_eq!(
        consumer.try_pop_array::<2>(),
        Err(crate::ExactError::Unavailable {
            requested: 2,
            available: 1
        })
    );
    assert_eq!(consumer.occupied_len(), 2);
    assert_eq!(consumer.try_pop_array::<1>(), Ok([()]));
}
