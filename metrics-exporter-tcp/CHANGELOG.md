# Changelog
All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

<!-- next-header -->

## [Unreleased] - ReleaseDate

## [0.12.0] - 2026-11-30

### Changed

- Update `metrics` to `0.25`.
- Bump MSRV to 1.85. ([#732](https://github.com/metrics-rs/metrics/pull/732))
- Compile `proto/event.proto` with `protox`, so building no longer needs `protoc`. ([#728](https://github.com/metrics-rs/metrics/pull/728))
- The `drive_connection` tracing span is now created at `TRACE` level instead of `INFO`, matching
  the other spans in this crate. ([#730](https://github.com/metrics-rs/metrics/pull/730))

### Fixed

- Fixed a double decrement of the connected client count when a client disconnect was detected
  while sending metrics. The count could wrap around, after which the exporter stopped sending
  metrics to any client after a single connect/disconnect cycle. ([#703](https://github.com/metrics-rs/metrics/pull/703))

## [0.11.2] - 2026-04-28

### Fixed

- All packets in the TCP receive buffer are now decoded per read; previously, queued packets after the
  first could be silently dropped. ([#660](https://github.com/metrics-rs/metrics/pull/660))

## [0.11.1] - 2025-04-20

### Changed

- Removed build-time dependency on `home` crate.
- Updated `rand` to `0.9`. ([#556](https://github.com/metrics-rs/metrics/pull/556))

## [0.11.0] - 2024-10-12

### Added

- Added `Debug` derive to numerous types. ([#504](https://github.com/metrics-rs/metrics/pull/504))

### Changed

- Updated `mio` to `1.0`.
- Bump MSRV to 1.71.1. ([#530](https://github.com/metrics-rs/metrics/pull/530))

## [0.10.0] - 2024-05-27

### Changed

- Bump MSRV to 1.70.0.

## [0.9.0] - 2023-12-24

### Changed

- Bump MSRV to 1.65.0.

## [0.8.0] - 2023-04-16

### Changed

- Bump MSRV to 1.61.0.
- Implemented `std::error::Error` for `Error`.

## [0.7.0] - 2022-07-20

### Changed

- Update `metrics` to `0.20`.

## [0.6.0] - 2022-01-14

### Changed
- Updated various dependencies in order to properly scope dependencies to only the necessary feature
  flags, and thus optimize build times and reduce transitive dependencies.
- Updated to the new handle-based design of `metrics`.

## [0.5.1] - 2021-09-16

### Changed
- Simple release to bump dependencies.

## [0.5.0] - 2021-07-15

## [0.4.0] - 2021-05-18

## [0.3.0] - 2021-05-03

### Changed
- Bumped `metrics` dependency to `0.15` and updated the necessary APIs.

## [0.2.0] - 2021-02-02
### Changed
- Bumped `metrics` dependency to `0.14`.

## [0.1.0] - 2021-01-22
### Added
- Genesis of the crate.
