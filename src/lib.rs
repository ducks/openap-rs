//! Typed access to externally supplied OpenAP aircraft and WRAP kinematic data.
//!
//! The data directory is supplied by the caller and is not included in this crate.
//! These empirical estimates are for simulation and research, not operational aviation.

mod aircraft;
mod database;
mod departure;
mod error;
mod wrap;

pub use aircraft::{Aircraft, Cruise, Engine, EngineOptions, Fuselage, Wing};
pub use database::Database;
pub use departure::{
    DepartureOptions, DeparturePhase, DepartureProfile, DepartureRunway, DepartureState,
    LocatedDeparture, LocatedDepartureState,
};
pub use error::{Error, Result};
pub use wrap::{KinematicStatistic, Wrap};
