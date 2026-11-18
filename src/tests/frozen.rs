#![allow(deprecated)]
use crate::{ArrayRb, traits::*};
#[test]
fn compatibility_name_uses_deferred_publication() {
    let mut rb = ArrayRb::<i32, 2>::default();
    let (p, mut c) = rb.split_ref();
    let mut p = p.freeze();
    p.try_push(1).unwrap();
    assert!(c.try_pop().is_none());
    p.commit();
    assert_eq!(c.try_pop(), Some(1));
}

#[test]
fn discard_drops_only_unpublished_writes() {
    use core::cell::Cell;
    struct Item<'a>(&'a Cell<usize>);
    impl Drop for Item<'_> {
        fn drop(&mut self) {
            self.0.set(self.0.get() + 1);
        }
    }
    let drops = Cell::new(0);
    let mut rb = ArrayRb::<Item<'_>, 3>::default();
    let (p, mut c) = rb.split_ref();
    let mut p = p.freeze();
    assert!(p.try_push(Item(&drops)).is_ok());
    p.commit();
    assert!(p.try_push(Item(&drops)).is_ok());
    assert!(p.try_push(Item(&drops)).is_ok());
    p.discard();
    assert_eq!(drops.get(), 2);
    drop(p);
    assert_eq!(c.clear(), 1);
    assert_eq!(drops.get(), 3);
}
