# Changelog
All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

<!-- next-header -->

## [Unreleased] - ReleaseDate

## [0.5.2] - 2026-11-30

### Changed

- Update `metrics` to `0.25` and `metrics-util` to `0.21`.
- Bump MSRV to 1.85. ([#732](https://github.com/metrics-rs/metrics/pull/732))
- Replaced `chrono` with `jiff` for rendering the current time. ([#732](https://github.com/metrics-rs/metrics/pull/732))
- Compile `proto/event.proto` with `protox`, so building no longer needs `protoc`. ([#728](https://github.com/metrics-rs/metrics/pull/728))

## [0.5.1] - 2026-04-28

### Fixed

- All packets in the TCP receive buffer are now decoded per read (shared decoder fix).
  ([#660](https://github.com/metrics-rs/metrics/pull/660))

## [0.5.0] - 2025-04-20

### Changed

- Switched from `tui` to `ratatui`. ([#505](https://github.com/metrics-rs/metrics/pull/505))
- Bump MSRV to 1.74.0.

## [0.4.0] - 2024-05-27

### Changed

- Bump MSRV to 1.70.0.

## [0.3.0] - 2023-12-24

### Fixed

- All addresses returned when trying to connect to the specified exporter endpoint will be tried, in
  order, instead of only trying the first and then giving up.
  ([#429](https://github.com/metrics-rs/metrics/pull/429))

### Changed

- Bump MSRV to 1.65.0.

## [0.2.0] - 2023-04-16

### Added

- Update `hdrhistogram`` dependency to 7.2

### Changed

- Bump MSRV to 1.61.0.
- Updated various dependencies in order to properly scope dependencies to only the necessary feature
  flags, and thus optimize build times and reduce transitive dependencies.
