# openap-rs

An early Rust library for reading aircraft characteristics and empirical kinematic statistics from user-supplied [OpenAP](https://github.com/junzis/openap) data. The first slice covers aircraft properties and takeoff / initial-climb statistics; it does not implement the full OpenAP toolkit.

This is for research and simulation. Empirical values and ranges are not certified operating limits and must not be used for aviation operations.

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

## Simulated departure profile

`DepartureProfile::from_wrap(&db.wrap("A320")?, DepartureOptions::default())` constructs a straight, still-air takeoff roll and initial climb. Sample it at any elapsed time; `LocatedDeparture` can project samples from a configured runway threshold and heading. The model ends at a configurable height above the runway, not the end of an actual departure procedure.

The profile interprets WRAP's takeoff distance as the distance to liftoff, an assumption that the field alone does not establish. It derives a constant roll acceleration from that distance and the liftoff speed; WRAP's independent acceleration estimate is available separately. It approximates calibrated airspeed as true airspeed and ignores wind, weight, thrust, turns, obstacles and air traffic control. Runway occupancy is only a geometric approximation. These are simulation assumptions, not verified aircraft performance or operational instructions.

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

The oracle records the upstream version and source file hashes and stays outside the repository. The comparison reads the same installed data files. It currently covers the aircraft properties and five takeoff/initial-climb statistics for a selected type, not the complete OpenAP API. See [design notes](docs/design.md) for scope, provenance, compatibility, and licensing considerations.

## Status and provenance

This is a small first implementation, not a complete port. The optional parity test checks a limited set of outputs against Python OpenAP 2.6.2; it does not establish model accuracy or complete compatibility. The [OpenAP repository](https://github.com/junzis/openap) identifies its library as LGPL-3.0, while its [handbook](https://openap.dev/openap.html#data) describes datasets as GPL. Check the exact version and files' terms before distributing a port or data. Upstream data is not included here. Shadow Tower is not yet connected to this crate.
