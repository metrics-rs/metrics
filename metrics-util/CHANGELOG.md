# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

<!-- next-header -->

## [Unreleased] - ReleaseDate

## [0.21.0] - 2026-11-30

### Changed

- Bump MSRV to 1.85. ([#732](https://github.com/metrics-rs/metrics/pull/732))
- Update `metrics` to `0.25`.
- `AtomicBucket` now uses per-thread stripes, which greatly improves performance when many threads
  write to the same bucket, at the cost of higher memory usage in that case. Elements returned by
  `data`/`data_with` are now grouped by the thread that wrote them, in arbitrary group order.
  `AtomicBucket<T>` is now `Send` whenever `T: Send`, and its `Debug` impl no longer requires
  `T: Debug`. The `crossbeam-epoch` dependency (and its implicit Cargo feature) was removed.
  ([#710](https://github.com/metrics-rs/metrics/pull/710))
- `Generational` (used by `GenerationalStorage`/`Recency`) now tracks modifications with a single
  "modified" bit, so the generation advances once per observation instead of once per
  modification, reducing contention between concurrent writers. ([#710](https://github.com/metrics-rs/metrics/pull/710))
- `DebuggingRecorder` and `Fanout` now share owned descriptions instead of copying them for every
  label set, snapshot, or inner recorder. ([#721](https://github.com/metrics-rs/metrics/pull/721))
- The `Prefix` layer now keeps the original key's shared label storage instead of copying the
  labels. ([#720](https://github.com/metrics-rs/metrics/pull/720))
- Documented that `Snapshotter::snapshot` drains recorded values: counters and gauges are reset to
  zero and histogram samples are cleared. ([#731](https://github.com/metrics-rs/metrics/pull/731))

### Fixed

- Fixed biased replacement sampling in `AtomicSamplingReservoir`: replacements are now drawn from
  every value seen so far, including the incoming one. A zero-capacity reservoir no longer panics
  and still tracks the count and sum. ([#727](https://github.com/metrics-rs/metrics/pull/727))
- `AtomicBucket` no longer leaks its contents when dropped without being cleared. ([#710](https://github.com/metrics-rs/metrics/pull/710))

## [0.20.4] - 2026-05-13

### Fixed

- Tightened the `metrics` dependency constraint to `^0.24.6` so that consumers of `metrics-util`
  resolve a fixed `metrics`. The `metrics 0.24.6` release fixes a duplicate-entry regression in
  `metrics::KeyHasher` that affected `metrics_util::registry::Registry` in versions 0.19.0
  through 0.20.1. `metrics-util 0.20.2+` carries its own no-op `KeyHasher` and is unaffected
  by `metrics::KeyHasher`'s behavior, but the dep bump documents the intended pairing.
  ([#694](https://github.com/metrics-rs/metrics/issues/694))

## [0.20.3] - 2026-04-30

### Fixed

- Tightened the `metrics` dependency constraint to `^0.24.5` to avoid build failures when an older
  `metrics 0.24.x` is locked. ([#692](https://github.com/metrics-rs/metrics/issues/692))

## [0.20.2] - 2026-04-28

### Added

- New `metrics_util::common::KeyHasher`, replacing the now-deprecated `metrics::KeyHasher`.
  ([#669](https://github.com/metrics-rs/metrics/pull/669))
- `Drain::count()` and `Drain::sum()` methods to expose true-value counts/sums on reservoir-sampled
  storage. ([#681](https://github.com/metrics-rs/metrics/pull/681))
- Blanket `Storage<K>` implementation for `Arc<T> where T: Storage<K>`.
  ([#657](https://github.com/metrics-rs/metrics/pull/657))
- `Summary::sum()` method to retrieve the running sum of recorded values.
  ([#650](https://github.com/metrics-rs/metrics/pull/650))

### Changed

- `DebuggingRecorder` uses `Key::to_retained()` for more efficient long-lived key storage.
  ([#688](https://github.com/metrics-rs/metrics/pull/688))

## [0.20.1] - 2025-11-28

### Fixed

- Fixed an atomicity violation in `AtomicSamplingReservoir::consume`.
  ([#606](https://github.com/metrics-rs/metrics/pull/606))

## [0.20.0] - 2025-06-20

### Changed

- No changes. This release replaces 0.19.2, as [#588](https://github.com/metrics-rs/metrics/pull/588) introduced a
  breaking change that should not have been released as a patch version.

## [0.19.2] - 2025-06-18

### Changed

- Taking a snapshot from `DebuggingRecorder` now has "consume" semantics for counters and gauges, matching the behavior
  observed for histograms. ([#588](https://github.com/metrics-rs/metrics/pull/588))

### Fixed

- Use the `AtomicU64` type exposed from `metrics::atomics` in `AtomicSamplingReservoir` to allow building on 32-bit
  platforms. ([#585](https://github.com/metrics-rs/metrics/pull/585))

## [0.19.1] - 2025-04-20

### Changed

- Updated `rand` to `0.9`. ([#556](https://github.com/metrics-rs/metrics/pull/556))

## [0.19.0] - 2025-01-06

### Added

- Added new module `storage` -- behind a feature flag of the same name -- which contains all storage implementations
  such as `Summary`, `Histogram`, `AtomicBucket`, etc.
- Added new histogram storage type, `AtomicSamplingReservoir`, which provides a memory-bounded histogram storage
  container utilizing reservoir sampling for statistically accurate sampling.

### Changed

- `FanoutBuilder` and `RouterBuilder` now both require recorders to be `Sync` to facilitate usage with being installed
  as the global recorder.
- Moved `AtomicBucket`, `Histogram`, and `Summary` to new `storage` module.

### Removed

- Removed `handles` feature which has been subsumed by the new `storage` feature flag.

## [0.18.0] - 2024-10-12

### Added

- Added `Debug` derive to numerous types. ([#504](https://github.com/metrics-rs/metrics/pull/504))

### Changed

- Replaced `num_cpus::get` with `std::thread::available_parallelism`.
  ([#500](https://github.com/metrics-rs/metrics/pull/500))
- Fixed a number of Clippy lints. ([#510](https://github.com/metrics-rs/metrics/pull/510))
- Added `Sync` constraint to generic parameter in `RecoverableRecorder` and `Stack`.
  ([#511](https://github.com/metrics-rs/metrics/pull/511))
- Bump MSRV to 1.71.1. ([#530](https://github.com/metrics-rs/metrics/pull/530))

## [0.17.0] - 2024-05-27

### Changed

- Bump MSRV to 1.70.0.
- `Snapshotter` now implements `Clone`.
  ([#472](https://github.com/metrics-rs/metrics/pull/472))
- Relaxed some bounds for different categories of methods on `Registry<K, S>`.
  ([#484](https://github.com/metrics-rs/metrics/pull/484))

## [0.16.3] - 2024-03-16

### Added

- New set of methods on `Registry` for getting a metric handle if it exists. ([#457](https://github.com/metrics-rs/metrics/pull/457))
- New set of methods on `Registry` for retaining metric handles that match a given predicate.
  ([#461](https://github.com/metrics-rs/metrics/pull/461))

### Fixed

- Bump `ahash` back to `0.8.8` to remove range constraint after an upstream fix was provided to
  remove the unnecessary MSRV bump.

## [0.16.2] - 2024-02-11

### Fixed

- Lock down the version of `ahash` to avoid unnecessary MSRV bumping.

## [0.16.1] - 2024-02-11

### Changed

- Bumped the `indexmap` and `hashbrown` dependencies to their latest versions. ([#438](https://github.com/metrics-rs/metrics/pull/438), [#439](https://github.com/metrics-rs/metrics/pull/439))

## [0.16.0] - 2023-12-24

### Fixed

- Fixed the `Debug` implementation for `bucket::Block<T>` which represented both an unsafe and
  logically incorrect usage of `crossbeam-epoch.`

### Changed

- Bump MSRV to 1.65.0.
- `RecoverableRecorder` no longer functions as a drop guard itself, and instead returns a new
  type, `RecoveryHandle<R>`, which provides that functionality. ([#414](https://github.com/metrics-rs/metrics/pull/414))

### Removed

- Support for per-thread mode in `DebuggingRecorder`. Users should now use
  `metrics::with_local_recorder` instead, which is inherently per-thread.

## [0.15.1] - 2023-07-02

### Added

- Added a new helper type, `RecoverableRecorder`, that allows installing a recorder and then
  recovering it later.

### Changed

- Update `aho-corasick` to `1.0`.
- Pinned `hashbrown` to `0.13.1` to avoid MSRV bump.

## [0.15.0] - 2023-04-16

### Changed

- Bump MSRV to 1.61.0.
- Switch to `metrics`-exposed version of `AtomicU64`.

## [0.14.0] - 2022-07-20

### Changed

- Updated `sketches-ddsketch` to `0.2.0`.
- Switched to using `portable_atomic` for 64-bit atomics on more architectures. (#313)

## [0.13.0] - 2022-05-30

### Fixed

- In `Summary`, some quantiles were previously mapped to an incorrect rank at low sample counts, leading to large swings
  in estimated values. ([#304](https://github.com/metrics-rs/metrics/pull/304))

### Changed

- Bumped the dependency on `metrics` to deal with a public API change.

## [0.12.1] - 2022-05-02

### Added

- A new per-thread mode for `DebuggingRecorder` that allows recording metrics on a per-thread basis to better supporting
  the testing of metrics in user applications where many tests are concurrently emitting metrics.

## [0.12.0] - 2022-03-10

### Added

- New storage type, `GenerationalStorage`, that provides the generational behavior of
  `GenerationalAtomicStorage`, nee `GenerationalPrimitives`, without being inherently coupled to
  using atomic storage.
### Changed

- Renamed `Primitives` to `Storage`, and publicly exposed it so that users can implement their own
  storage strategies.
- Renamed `StandardPrimitives` and `GenerationalPrimitives` to `AtomicStorage` and
  `GenerationalAtomicStorage`, respectively.
- Created a new top-level module, `registry`, that encompasses `Registry` and all `Registry`-related
  and dependent types.
- Exposed `DefaultHashable` publicly.
- Debugging utilities have been moved to a new `debugging` module, and `Snapshot` is now public.

## [0.11.1] - 2022-02-20

### Fixed

- `Recency` incorrectly failed to keep track of the latest generation when a previously-observed
  metric had changed generations since the first time it was observed.

## [0.11.0] - 2022-01-14

### Changed

- Updated various dependencies in order to properly scope dependencies to only the necessary feature
  flags, and thus optimize build times and reduce transitive dependencies.
- Many types are now behind their own feature flags to allow for optimizing build times and
  dependency tree.
- Updated to the new handle-based design of `metrics`.
- Updated `AtomicBucket` to use `MaybeUninit` and better documented the safety invariants in the
  various areas that use `unsafe`.
- `AtomicBucket` now correctly drops only initialized slots in a `Block`.

## [0.10.2] - 2021-12-12

### Changed

- Bump `atomic-shim` from 0.1 to 0.2.

## [0.10.1] - 2021-09-16

### Changed

- Simple release to bump dependencies.

## [0.10.0] - 2021-07-13

### Changed

- Bumped `metrics` dependency to correspond to the change in key hasher.

## [0.9.1] - 2021-05-24

### Changed

- Pin `crossbeam-epoch` to the correct version where `Atomic::compare_exchange` support was added.

## [0.9.0] - 2021-05-19

### Changed

- Reworked `Registry` to make generation tracking a configurable property at the type level.

## [0.8.0] - 2021-05-18

### Added

- New layer -- `Router` -- for routing specific metrics to target downstream recorders.
- `Registry::clear` allows clearing all metrics from the registry.

### Changed

- Updated all deprecated usages of `crossbeam_epoch::Atomic<T>::compare_and_set` to `compare_exchange`.

## [0.7.0] - 2021-05-03

### Changed

- Switched `Registry` over to supporting `&Key`.
- Switched from `dashmap` to `hashbrown`/`parking_lot` for `Registry`.
- Updated all layers to support the change from `Key` to `&Key` in `metrics::Recorder`.`

### Added

- Support for using the pre-hashed value of `Key` to speed up `Registry` operations.

## [0.6.2] - 2021-03-08

### Changed

- Fixed issue with ordering on `CompositeKey`. (#182)

## [0.6.1] - 2021-02-07

### Added

- Added `AbsoluteLayer` for supporting counters reported via absolute value.

## [0.6.0] - 2021-02-02

### Changed

- Bumped `metrics` dependency to `0.14`.

## [0.5.0] - 2021-01-23

### Changed

- `MetricKind` is now `MetricKindMask`, and `MetricKind` is used to define the source side i.e.
  `MetricKindMask` is used to match against `MetricKind`.

## [0.4.1] - 2021-01-22

- No changes.

## [0.4.0] - 2021-01-22

### Added

- Added multiple utility layers: prefix, filter, and fanout.
- Added `CompositeKey` for defining a metric kind/key combination.
- Added `Histogram` for defining a bucket-based histogram.
- Added `Registry` for storing metric handles mapped to a given key.
- Added `Summary`, based on DDSketch, as a more lightweight alternative to `hdrhistogram`.
- Added `DebuggingRecorder` to help tet various types that depend on a `Recorder`.
- Added `Recency` for tracking idle metrics.

### Removed

- Removed `StreamingIntegers` as we no longer use it, and `compressed_vec` is a better option.
- Removed `MetricsTree` as we no longer use it.

### Changed

- `AtomicBucket` now exposes `clear` and `clear_with` for both emptying the bucket and reading the
  values that were cleared, allowing behavior similiar to atomically swapping a fresh data structure
  in for another.

## [0.3.1] - 2019-11-21

### Changed

- Updated to crossbeam-epoch 0.8 and switched directly to crossbeam-utils for tests.

## [0.3.0] - 2019-04-30

### Added

- `MetricTree` allows storing hierarchical metric values while being serializable by serde. (#38)

## [0.2.1] - 2019-06-12

Erroneously bumped/published.  No changes.

## [0.2.0] - 2019-06-11

### Added

- `StreamingIntegers` allows holding a set of integers in a compressed format in-memory. (#13)
- `AtomicBucket` provides an append-only list of items that can be snapshot without stopping writes. (#13)

## [0.1.0] - 2019-04-23

### Added

- Effective birth of the crate.
