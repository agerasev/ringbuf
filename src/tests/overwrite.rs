use super::Rb;
use crate::storage::Array;

#[test]
fn push() {
    let mut rb = Rb::<Array<i32, 2>>::default();

    assert_eq!(rb.push_overwrite(0), None);
    assert_eq!(rb.push_overwrite(1), None);
    assert_eq!(rb.push_overwrite(2), Some(0));

    assert_eq!(rb.try_pop(), Some(1));
    assert_eq!(rb.try_pop(), Some(2));
    assert_eq!(rb.try_pop(), None);
}

#[test]
fn push_iter() {
    let mut rb = Rb::<Array<i32, 2>>::default();
    rb.push_iter_overwrite([0, 1, 2, 3, 4, 5].into_iter());
    assert!(rb.iter().copied().eq([4, 5]));
}

#[test]
fn push_slice() {
    let mut rb = Rb::<Array<i32, 2>>::default();
    rb.push_slice_overwrite(&[0, 1, 2, 3, 4, 5]);
    assert!(rb.iter().copied().eq([4, 5]));
}

#[test]
fn overwrite_recovers_abandoned_slots_before_evicting_queued_items() {
    use crate::{
        indices::{AtomicIndices, Indices, LocalIndices},
        markers::NoMarkers,
        traits::{Observer, Producer, SplitRef},
    };

    fn with_abandoned_claim<I: Indices>() -> crate::Rb<Array<i32, 3>, I, NoMarkers> {
        let mut rb = crate::Rb::<Array<i32, 3>, I, NoMarkers>::default();
        {
            let (mut producer, consumer) = rb.split_ref();
            producer.push_slice(&[1, 2]);
            core::mem::forget(consumer.into_deferred());
            producer.try_push(3).unwrap();
        }
        assert_eq!((rb.retained_len(), rb.queued_len()), (3, 1));
        rb
    }

    fn check<I: Indices>() {
        let mut rb = with_abandoned_claim::<I>();
        assert_eq!(rb.push_overwrite(4), None);
        assert_eq!(rb.retained_len(), 2);
        assert!(rb.pop_iter().eq([3, 4]));

        let mut rb = with_abandoned_claim::<I>();
        rb.push_slice_overwrite(&[4, 5]);
        assert!(rb.pop_iter().eq([3, 4, 5]));
    }

    check::<LocalIndices>();
    check::<AtomicIndices>();
}
