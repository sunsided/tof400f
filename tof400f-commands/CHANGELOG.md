# Changelog

All notable changes to this project will be documented in this file.
This project uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.1](https://github.com/sunsided/tof400f/compare/tof400f-commands-v0.1.0...tof400f-commands-v0.1.1) - 2026-12-09

## [0.1.0](https://github.com/sunsided/tof400f/releases/tag/tof400f-commands-v0.1.0) - 2026-12-09

### Added

- One type per holding register of the TOF400F Modbus map, with the documented values.
- `Read<R>` and `Write<R>` commands on `hardware-commands`.
- `OffsetCorrection` holds a signed `i16`; a module reads `0xFFE5` as −27.
- `Distance::Invalid` for the `0xFFFF` the module reports without a valid measurement.
