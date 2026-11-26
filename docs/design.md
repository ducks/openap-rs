# Design notes

`openap-rs` is an early Rust implementation of a narrow part of the OpenAP aircraft-performance toolkit. Its first target is inspecting aircraft properties and empirical takeoff and initial-climb parameters for a selected aircraft type. It is not a replacement for the full OpenAP project, a flight dynamics engine, or operational aircraft performance data.

## Scope

OpenAP has distinct aircraft-property and WRAP kinematics datasets. The port should preserve their separate source files and synonym behavior. The initial library reads an explicitly supplied data directory; it does not download or embed upstream data. It returns structured results with explicit units and propagates missing or invalid data as errors. A later application can use these values for a simplified simulator, but empirical defaults and statistical ranges are not certified aircraft operating limits.

## Compatibility and verification

Compare Rust results with the upstream Python library using the same OpenAP release, identical aircraft and data files. A compatibility check should report which version, type, data and fields it tested, and distinguish a successful Python execution from a stored expected result. Numeric comparisons must define a tolerance, and examples should label units: takeoff speed in m/s, takeoff distance in km, acceleration in m/s², initial-climb speed and vertical rate in m/s. OpenAP has other APIs using different units; units must be checked per function.

Do not silently resolve an aircraft synonym using the WRAP synonym table, or assume all OpenAP modules have the same defaults. Do not invent values when a file or field is missing. Aircraft models have coverage gaps and statistical approximations.

## Licensing and provenance

The [OpenAP source repository](https://github.com/junzis/openap) identifies its library as LGPL-3.0. The [OpenAP handbook](https://openap.dev/openap.html#data) describes model datasets as GPL. The translated library is released under LGPL-3.0-only with upstream attribution in NOTICE and both license texts included. Dataset terms remain separate; no upstream dataset is redistributed here. A Rust translation does not itself remove upstream obligations. This project initially avoids bundling upstream data; it can be pointed at a user's local copy for testing. Any independently developed Rust code and synthetic test fixtures should retain a clear provenance.

## Deferred work

Full flight dynamics, complete data coverage, aerodynamics, fuel, emissions, optimization, live synchronization with upstream, and certification are out of scope for the initial slice. The optional Shadow Tower departure already uses this crate. Its API remains unstable, and model parity is not real-world performance validation.
