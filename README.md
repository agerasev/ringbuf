> The `v7` branch contains the experimental endpoint API. See
> [migration notes](docs/migration-0.6.md), [design and milestones](docs/design-0.6.md),
> and the [deferred endpoint example](examples/deferred.rs).

# ringbuf

[![Crates.io][crates_badge]][crates]
[![Docs.rs][docs_badge]][docs]
[![Github Actions][github_badge]][github]
[![Gitlab CI][gitlab_badge]][gitlab]
[![License][license_badge]][license]

[crates_badge]: https://img.shields.io/crates/v/ringbuf.svg
[docs_badge]: https://docs.rs/ringbuf/badge.svg
[github_badge]: https://github.com/agerasev/ringbuf/actions/workflows/test.yml/badge.svg
[gitlab_badge]: https://gitlab.com/agerasev/ringbuf/badges/master/pipeline.svg
[license_badge]: https://img.shields.io/crates/l/ringbuf.svg

[crates]: https://crates.io/crates/ringbuf
[docs]: https://docs.rs/ringbuf
[github]: https://github.com/agerasev/ringbuf/actions/workflows/test.yml
[gitlab]: https://gitlab.com/agerasev/ringbuf/-/pipelines?scope=branches&ref=master
[license]: #license

Lock-free SPSC FIFO ring buffer with direct access to inner data.

## Features

+ Lock-free operations - they succeed or fail immediately without blocking or waiting.
+ Arbitrary item type (not only `Copy`).
+ Items can be inserted and removed one by one or many at once.
+ Thread-safe direct access to the internal ring buffer memory.
+ `Read` and `Write` implementation.
+ Overwriting insertion support.
+ Different types of buffers and underlying storages.
+ Can be used without `std` and even without `alloc` (using only statically-allocated memory).
+ Async and blocking versions (see [this section](#derived-crates)).
+ Can optionally use the [`portable-atomic`](https://crates.io/crates/portable-atomic) crate to allow usage on smaller systems without CAS operations.

# Standalone buffer access

Backing buffers provide inherent methods such as `try_push`, `try_pop`,
`push_slice`, and `pop_iter`. All data access on the backing buffer requires
`&mut self`, including read-only views. Metadata supports shared access.
Endpoint data views also borrow the endpoint mutably, so a consumer can recover
a forgotten deferred reservation before exposing its contents. A standalone buffer
implements both `Producer` and `Consumer`. `Exclusive::new(rb)` and
`rb.as_exclusive()` provide the owned and borrowed forms of the exclusive adapter.
See [buffer ownership and data views](docs/ownership.md).

# Usage

At first you need to create the ring buffer itself. `HeapRb` is recommended but you may [choose another one](#types).

The ring buffer can be split into a pair of `Producer` and `Consumer` endpoints.
Producer is used to insert items to the ring buffer, consumer - to remove items from it.

# Types

There are several types of ring buffers provided:

+ `LocalRb`. Only for single-threaded use.
+ `SharedRb`. Can be shared between threads. Its frequently used instances:
  + `HeapRb`. Contents are stored in dynamic memory. *Recommended for use in most cases.*
  + `StaticRb`. Contents can be stored in statically-allocated memory.

You may also provide your own generic parameters.

# Performance

`SharedRb` needs to synchronize CPU cache between CPU cores. This synchronization has some overhead.
To avoid multiple unnecessary synchronizations you may use methods that operate many items at once(`push_slice`/`push_iter`, `pop_slice`, etc.).
Caching endpoints also avoid repeatedly fetching the opposite endpoint's index when progress is possible.
Direct and cached endpoints publish each completed operation immediately.
On a deferred endpoint, `commit()` or dropping the endpoint publishes pending
progress. If an iterator panics during `push_iter`, its initialized prefix is
retained according to the same publication policy.

`freeze()` and the deprecated `FrozenProd` and `FrozenCons` names use deferred
semantics. `FrozenProd::discard()` drops every pending write and preserves
previously committed items. Use `defer()` for a temporary batch or
`into_deferred()` to convert an endpoint.

`skip` and `clear` take constant time for items without destructors, such as `u8`.
Items that need destruction are dropped individually, with each slot kept occupied until its destructor finishes.

For single-threaded usage `LocalRb` is recommended because it is slightly faster than `SharedRb` due to absence of CPU cache synchronization.

`PopIter` yields only the items present when it is created and releases each slot according to its endpoint’s publication policy.
Use `pop_slice` to batch removals.

## Examples

### Simple

```rust
use ringbuf::{traits::*, HeapRb};

let rb = HeapRb::<i32>::new(2);
let (mut prod, mut cons) = rb.split();

prod.try_push(0).unwrap();
prod.try_push(1).unwrap();
assert_eq!(prod.try_push(2), Err(2));

assert_eq!(cons.try_pop(), Some(0));

prod.try_push(2).unwrap();

assert_eq!(cons.try_pop(), Some(1));
assert_eq!(cons.try_pop(), Some(2));
assert_eq!(cons.try_pop(), None);
```

### No heap

```rust
use ringbuf::{traits::*, StaticRb};

const RB_SIZE: usize = 1;
let mut rb = StaticRb::<i32, RB_SIZE>::default();
let (mut prod, mut cons) = rb.split_ref();

assert_eq!(prod.try_push(123), Ok(()));
assert_eq!(prod.try_push(321), Err(321));

assert_eq!(cons.try_pop(), Some(123));
assert_eq!(cons.try_pop(), None);
```

## Overwrite

Ring buffer can be used in overwriting mode when insertion overwrites the oldest element if the buffer is full.

```rust
use ringbuf::{traits::*, HeapRb};

let mut rb = HeapRb::<i32>::new(2);

assert_eq!(rb.push_overwrite(0), None);
assert_eq!(rb.push_overwrite(1), None);
assert_eq!(rb.push_overwrite(2), Some(0));

assert_eq!(rb.try_pop(), Some(1));
assert_eq!(rb.try_pop(), Some(2));
assert_eq!(rb.try_pop(), None);
```

Note that `push_overwrite` requires exclusive access to the ring buffer
so to perform it concurrently you need to guard the ring buffer with mutex or some other lock.

# Implementation details

## Capacity

Capacity must be in `1..=usize::MAX / 2`, including for zero-sized items.
`new` panics if the capacity is zero or exceeds this limit. Heap buffers also
provide `try_new`, which returns `CreateError::Capacity` for invalid capacity
or `CreateError::Allocation` when storage allocation fails.

## Implementing custom endpoints

Custom producers and consumers implement the unsafe `RawProducer` and
`RawConsumer` contracts respectively. Both build on `RawObserver` for storage
and cursor bounds. `RawRingBuffer` adds ownership tracking for backing buffers.
The corresponding unsafe delegation traits forward these operations to a stable base.

# Derived crates

+ [`ringbuf-blocking`](https://crates.io/crates/ringbuf-blocking)
+ [`async-ringbuf`](https://crates.io/crates/async-ringbuf)

# License

Licensed under either of

 * Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or http://www.apache.org/licenses/LICENSE-2.0)
 * MIT license ([LICENSE-MIT](LICENSE-MIT) or http://opensource.org/licenses/MIT)

at your option.

## Contribution

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any
additional terms or conditions.
