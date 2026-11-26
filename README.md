# openap-rs

**Work in progress:** This is an early, partial port with an unstable API. Expect changes and gaps in OpenAP compatibility; it is not yet a drop-in replacement for Python OpenAP.

An early Rust library for reading aircraft characteristics and empirical kinematic statistics from user-supplied [OpenAP](https://github.com/junzis/openap) data. It covers aircraft properties, WRAP statistics, and deterministic climb generation; it does not implement the full OpenAP toolkit.

This is for research and simulation. Empirical values and ranges are not certified operating limits and must not be used for aviation operations.

## Install

```sh
cargo add openap-rs@20261126.0.0
```

Or add `openap-rs = "20261126.0.0"` under `[dependencies]` in `Cargo.toml`.
Versions use the date-based `YYYYMMDD.0.0` format. The date identifies the release;
it does not imply API stability. The Rust import name is `openap_rs`. This is an unofficial partial port, not an
upstream OpenAP release.

## Use

Supply the path to the `openap/data` directory from a compatible OpenAP installation or checkout. The library does not download or bundle the upstream data.

```rust
use openap_rs::{Database, Result};

fn main() -> Result<()> {
    let db = Database::open("/path/to/openap/openap/data")?;
    let aircraft = db.aircraft("A320")?;
    let kinematics = db.wrap("A320")?;
    let takeoff = kinematics.takeoff_speed()?;
    let climb = kinematics.initclimb_vs()?;

    println!("{}", aircraft.aircraft);
    println!("Liftoff speed: {} m/s", takeoff.default);
    println!("Initial climb rate: {} m/s", climb.default);
    Ok(())
}
```

The `aircraft` lookup uses exact type codes by default, while `wrap` enables the separate WRAP synonym mapping by default, matching the corresponding upstream behaviors. Methods are available to explicitly control synonym resolution. `Wrap` exposes the requested and resolved type codes. Missing files, missing data, and malformed records return errors rather than invented values.

## OpenAP climb generation

`InitialClimb::from_wrap(&db.wrap("A320")?, 1.0)` produces the raw takeoff and initial-climb rows of OpenAP 2.6.2's noise-free `FlightGenerator.climb`, up to (but excluding) 1,500 ft. Each row contains time, altitude, distance, speed, vertical speed and phase. The generator advances in discrete steps and uses OpenAP's takeoff acceleration, climb rate, and airspeed conversions.

For the complete noise-free climb, `Climb::from_wrap(&db.wrap("A320")?, 1.0, None)` includes OpenAP’s pre-constant-CAS, constant-CAS, constant-Mach, and short cruise segments. The optional third argument sets cruise altitude in feet. This is still a partial OpenAP port: noise, random parameters, airport location, and ground tracks are not implemented. It starts at zero altitude like the upstream generator. The parity test compares raw rows against Python OpenAP; it does not establish real-world accuracy.

## Develop

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

The ordinary test suite uses synthetic fixtures and does not require a Python installation or upstream data. To compare one aircraft against the actual Python implementation, install `openap==2.6.2` in an isolated Python environment, then run:

```sh
python tools/openap_oracle.py --output /tmp/openap-a320-oracle.json
OPENAP_ORACLE_JSON=/tmp/openap-a320-oracle.json cargo test --test upstream_parity -- --ignored
```

The oracle records the upstream version and source file hashes and stays outside the repository. The comparison reads the same installed data files. It covers aircraft properties, five WRAP statistics, and raw climb trajectory rows for the selected type, not the complete OpenAP API. See [design notes](docs/design.md) for scope, provenance, compatibility, and licensing considerations.

## Status and provenance

This is a small first implementation, not a complete port. The optional parity test checks a limited set of outputs against Python OpenAP 2.6.2; it does not establish model accuracy or complete compatibility. This Rust port is distributed under LGPL-3.0-only. See [LICENSE](LICENSE),
[LICENSE-GPL-3.0](LICENSE-GPL-3.0), and [NOTICE](NOTICE) for upstream attribution
and the translated portions. Upstream datasets are not included and retain their
own terms. Shadow Tower uses this crate for its optional OpenAP departure profile.


A complete example is included:

```sh
cargo run --example climb -- /path/to/openap/openap/data A320
```

To obtain a compatible data directory and run the optional parity checks:

```sh
python3 -m venv /tmp/openap-reference
/tmp/openap-reference/bin/pip install openap==2.6.2
/tmp/openap-reference/bin/python -c 'from pathlib import Path; import openap; print(Path(openap.__file__).parent / "data")'
/tmp/openap-reference/bin/python tools/openap_oracle.py --aircraft A320 --output /tmp/openap-a320-oracle.json
OPENAP_ORACLE_JSON=/tmp/openap-a320-oracle.json cargo test --test upstream_parity -- --ignored
```

The library only needs the data files at runtime; Python is used here to install
the reference release and generate comparison results.
