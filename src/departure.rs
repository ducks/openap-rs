//! Deterministic, simplified takeoff and initial climb using externally supplied WRAP statistics.
//!
//! This is an illustrative kinematic profile, not a flight dynamics model or an
//! aircraft operating procedure. See [`DepartureProfile`] for its assumptions.
use crate::{Error, Result, Wrap};
use serde::{Deserialize, Serialize};

/// User-controlled assumptions for a simulated departure.
#[derive(Clone, Copy, Debug)]
pub struct DepartureOptions {
    /// End the profile at this height above the departure runway, in metres.
    pub target_height_agl_m: f64,
    /// Time to transition smoothly to the WRAP initial-climb estimates.
    pub climb_transition_seconds: f64,
}
impl Default for DepartureOptions {
    fn default() -> Self {
        Self {
            target_height_agl_m: 1_000.0,
            climb_transition_seconds: 20.0,
        }
    }
}

/// Simulation phase. Completion means the configured climb height was reached,
/// not that a real-world departure procedure has been completed.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub enum DeparturePhase {
    TakeoffRoll,
    InitialClimb,
    ProfileComplete,
}

/// A point on the profile; all distances and speeds use SI units.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
pub struct DepartureState {
    /// Sampled time since the roll began, capped at profile completion.
    pub elapsed_seconds: f64,
    pub phase: DeparturePhase,
    /// Horizontal distance from the start of the roll along a straight ground track.
    pub distance_m: f64,
    /// Height above the departure runway; not altitude above mean sea level.
    pub height_agl_m: f64,
    pub ground_speed_mps: f64,
    pub vertical_speed_mps: f64,
    pub on_ground: bool,
}

/// A simple straight-line, still-air departure profile calibrated to WRAP defaults.
///
/// The roll uses constant acceleration chosen to reach the empirical liftoff speed
/// at the empirical takeoff distance, which this model assumes is ground-roll
/// distance; the WRAP field alone does not establish that interpretation.
/// WRAP's separately estimated acceleration is
/// retained for comparison: the three empirical defaults need not be mutually
/// consistent. Climb ramps smoothly from liftoff speed to an initial-climb
/// calibrated-airspeed *proxy*, and to the empirical vertical rate. It assumes no
/// wind and approximates calibrated airspeed as true airspeed; this is not exact.
/// It does not model aircraft weight, thrust, runway conditions, gear, turns,
/// obstacle clearance, runway elevation, or operational procedures.
#[derive(Clone, Debug)]
pub struct DepartureProfile {
    liftoff_speed_mps: f64,
    takeoff_distance_m: f64,
    observed_acceleration_mps2: f64,
    modeled_acceleration_mps2: f64,
    climb_horizontal_speed_mps: f64,
    climb_vertical_speed_mps: f64,
    roll_seconds: f64,
    climb_seconds: f64,
    options: DepartureOptions,
}

/// Runway origin and straight ground track for a simulated departure.
#[derive(Clone, Copy, Debug)]
pub struct DepartureRunway {
    pub latitude_deg: f64,
    pub longitude_deg: f64,
    pub elevation_m: f64,
    pub heading_true_deg: f64,
    pub length_m: f64,
}

/// A sampled profile positioned relative to a runway.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LocatedDepartureState {
    pub motion: DepartureState,
    pub latitude_deg: f64,
    pub longitude_deg: f64,
    pub altitude_msl_m: f64,
    /// A geometric approximation, not an operational runway occupancy decision.
    pub over_runway: bool,
}

/// Projects a profile onto a straight, great-circle track from a runway threshold.
#[derive(Clone, Debug)]
pub struct LocatedDeparture {
    profile: DepartureProfile,
    runway: DepartureRunway,
}

impl LocatedDeparture {
    pub fn new(profile: DepartureProfile, runway: DepartureRunway) -> Result<Self> {
        if !runway.latitude_deg.is_finite()
            || !(-90.0..=90.0).contains(&runway.latitude_deg)
            || !runway.longitude_deg.is_finite()
            || !(-180.0..=180.0).contains(&runway.longitude_deg)
            || !runway.heading_true_deg.is_finite()
            || !(0.0..360.0).contains(&runway.heading_true_deg)
            || !runway.elevation_m.is_finite()
            || !runway.length_m.is_finite()
            || runway.length_m <= 0.0
        {
            return Err(Error::InvalidDepartureParameter("runway geometry"));
        }
        if profile.takeoff_distance_m() > runway.length_m {
            return Err(Error::InvalidDepartureParameter(
                "takeoff distance exceeds runway length",
            ));
        }
        Ok(Self { profile, runway })
    }

    pub fn profile(&self) -> &DepartureProfile {
        &self.profile
    }

    pub fn sample(&self, elapsed_seconds: f64) -> Result<LocatedDepartureState> {
        let motion = self.profile.sample(elapsed_seconds)?;
        let angular = motion.distance_m / 6_371_008.8;
        let lat = self.runway.latitude_deg.to_radians();
        let lon = self.runway.longitude_deg.to_radians();
        let bearing = self.runway.heading_true_deg.to_radians();
        let dest_lat = (lat.sin() * angular.cos() + lat.cos() * angular.sin() * bearing.cos())
            .clamp(-1.0, 1.0)
            .asin();
        let dest_lon = lon
            + (bearing.sin() * angular.sin() * lat.cos())
                .atan2(angular.cos() - lat.sin() * dest_lat.sin());
        Ok(LocatedDepartureState {
            motion,
            latitude_deg: dest_lat.to_degrees(),
            longitude_deg: (dest_lon.to_degrees() + 180.0).rem_euclid(360.0) - 180.0,
            altitude_msl_m: self.runway.elevation_m + motion.height_agl_m,
            over_runway: motion.distance_m <= self.runway.length_m,
        })
    }
}
impl DepartureProfile {
    /// Construct a profile from the default statistics in a WRAP dataset.
    pub fn from_wrap(wrap: &Wrap, options: DepartureOptions) -> Result<Self> {
        let liftoff = wrap.takeoff_speed()?.default;
        let distance = wrap.takeoff_distance()?.default * 1_000.0;
        let observed_accel = wrap.takeoff_acceleration()?.default;
        let climb_speed = wrap.initclimb_vcas()?.default;
        let climb_vertical = wrap.initclimb_vs()?.default;
        Self::new(
            liftoff,
            distance,
            observed_accel,
            climb_speed,
            climb_vertical,
            options,
        )
    }
    fn new(
        liftoff: f64,
        distance: f64,
        observed_accel: f64,
        climb_speed: f64,
        climb_vertical: f64,
        options: DepartureOptions,
    ) -> Result<Self> {
        for (name, value) in [
            ("liftoff speed", liftoff),
            ("takeoff distance", distance),
            ("observed acceleration", observed_accel),
            ("initial-climb airspeed", climb_speed),
            ("initial-climb vertical rate", climb_vertical),
            ("target height", options.target_height_agl_m),
            ("climb transition", options.climb_transition_seconds),
        ] {
            if !value.is_finite() || value <= 0.0 {
                return Err(Error::InvalidDepartureParameter(name));
            }
        }
        if climb_vertical >= climb_speed {
            return Err(Error::InvalidDepartureParameter(
                "initial-climb vertical rate must be below airspeed",
            ));
        }
        let accel = liftoff * liftoff / (2.0 * distance);
        let roll = liftoff / accel;
        let horizontal = (climb_speed * climb_speed - climb_vertical * climb_vertical).sqrt();
        let transition = options.climb_transition_seconds;
        let ramp_height = 0.5 * climb_vertical * transition;
        let climb_seconds = if options.target_height_agl_m <= ramp_height {
            (2.0 * options.target_height_agl_m * transition / climb_vertical).sqrt()
        } else {
            options.target_height_agl_m / climb_vertical + transition / 2.0
        };
        if ![accel, roll, horizontal, climb_seconds, roll + climb_seconds]
            .iter()
            .all(|v| v.is_finite() && *v > 0.0)
        {
            return Err(Error::InvalidDepartureParameter("derived profile"));
        }
        Ok(Self {
            liftoff_speed_mps: liftoff,
            takeoff_distance_m: distance,
            observed_acceleration_mps2: observed_accel,
            modeled_acceleration_mps2: accel,
            climb_horizontal_speed_mps: horizontal,
            climb_vertical_speed_mps: climb_vertical,
            roll_seconds: roll,
            climb_seconds,
            options,
        })
    }
    pub fn roll_duration_seconds(&self) -> f64 {
        self.roll_seconds
    }
    pub fn duration_seconds(&self) -> f64 {
        self.roll_seconds + self.climb_seconds
    }
    pub fn takeoff_distance_m(&self) -> f64 {
        self.takeoff_distance_m
    }
    pub fn modeled_acceleration_mps2(&self) -> f64 {
        self.modeled_acceleration_mps2
    }
    pub fn observed_acceleration_mps2(&self) -> f64 {
        self.observed_acceleration_mps2
    }

    /// Sample after the roll begins. Sampling after the end returns the final sample.
    pub fn sample(&self, elapsed_seconds: f64) -> Result<DepartureState> {
        if !elapsed_seconds.is_finite() || elapsed_seconds < 0.0 {
            return Err(Error::InvalidDepartureParameter("elapsed time"));
        }
        let elapsed = elapsed_seconds.min(self.duration_seconds());
        if elapsed < self.roll_seconds {
            return Ok(DepartureState {
                elapsed_seconds: elapsed,
                phase: DeparturePhase::TakeoffRoll,
                distance_m: 0.5 * self.modeled_acceleration_mps2 * elapsed * elapsed,
                height_agl_m: 0.0,
                ground_speed_mps: self.modeled_acceleration_mps2 * elapsed,
                vertical_speed_mps: 0.0,
                on_ground: true,
            });
        }
        let climb = elapsed - self.roll_seconds;
        let transition = self.options.climb_transition_seconds;
        let ramp = climb.min(transition);
        let delta = self.climb_horizontal_speed_mps - self.liftoff_speed_mps;
        let distance = self.takeoff_distance_m
            + self.liftoff_speed_mps * ramp
            + 0.5 * delta * ramp * ramp / transition
            + self.climb_horizontal_speed_mps * (climb - ramp);
        let height = 0.5 * self.climb_vertical_speed_mps * ramp * ramp / transition
            + self.climb_vertical_speed_mps * (climb - ramp);
        let complete = elapsed >= self.duration_seconds();
        Ok(DepartureState {
            elapsed_seconds: elapsed,
            phase: if complete {
                DeparturePhase::ProfileComplete
            } else {
                DeparturePhase::InitialClimb
            },
            distance_m: distance,
            height_agl_m: height.min(self.options.target_height_agl_m),
            ground_speed_mps: self.liftoff_speed_mps + delta * ramp / transition,
            vertical_speed_mps: self.climb_vertical_speed_mps * ramp / transition,
            on_ground: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn profile() -> DepartureProfile {
        DepartureProfile::new(80.0, 1600.0, 1.8, 85.0, 10.0, DepartureOptions::default()).unwrap()
    }
    #[test]
    fn located_departure_tracks_runway_and_rejects_short_runways() {
        let runway = DepartureRunway {
            latitude_deg: 45.0,
            longitude_deg: -122.0,
            elevation_m: 10.0,
            heading_true_deg: 90.0,
            length_m: 3000.0,
        };
        assert!(LocatedDeparture::new(
            profile(),
            DepartureRunway {
                length_m: 1000.0,
                ..runway
            }
        )
        .is_err());
        let route = LocatedDeparture::new(profile(), runway).unwrap();
        let start = route.sample(0.0).unwrap();
        near(start.latitude_deg, 45.0);
        near(start.longitude_deg, -122.0);
        near(start.altitude_msl_m, 10.0);
        assert!(start.over_runway);
        let lift = route
            .sample(route.profile().roll_duration_seconds())
            .unwrap();
        assert!(lift.longitude_deg > start.longitude_deg);
        assert!(lift.over_runway);
        let end = route.sample(route.profile().duration_seconds()).unwrap();
        assert!(!end.over_runway);
        near(end.altitude_msl_m, 1010.0);
        assert_eq!(end.motion.phase, DeparturePhase::ProfileComplete);
    }
    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-6, "{a} != {b}");
    }
    #[test]
    fn reaches_liftoff_and_climb_height_continuously() {
        let p = profile();
        let initial = p.sample(0.0).unwrap();
        assert!(initial.on_ground);
        near(initial.distance_m, 0.0);
        let just_before = p.sample(p.roll_duration_seconds() - 0.00001).unwrap();
        let lift = p.sample(p.roll_duration_seconds()).unwrap();
        assert!(!lift.on_ground);
        near(lift.distance_m, 1600.0);
        near(lift.ground_speed_mps, 80.0);
        near(lift.height_agl_m, 0.0);
        near(lift.vertical_speed_mps, 0.0);
        assert!((lift.distance_m - just_before.distance_m) < 0.001);
        let end = p.sample(p.duration_seconds()).unwrap();
        assert_eq!(end.phase, DeparturePhase::ProfileComplete);
        near(end.height_agl_m, 1000.0);
        assert!(end.distance_m > 1600.0);
        assert_eq!(end, p.sample(p.duration_seconds() + 100.0).unwrap());
        near(p.modeled_acceleration_mps2(), 2.0);
        near(p.observed_acceleration_mps2(), 1.8);
    }
    #[test]
    fn reported_speeds_match_position_changes() {
        let p = profile();
        for t in [10.0, p.roll_seconds + 5.0, p.roll_seconds + 25.0] {
            let eps = 0.00001;
            let a = p.sample(t - eps).unwrap();
            let b = p.sample(t + eps).unwrap();
            let at = p.sample(t).unwrap();
            near(
                (b.distance_m - a.distance_m) / (2.0 * eps),
                at.ground_speed_mps,
            );
            near(
                (b.height_agl_m - a.height_agl_m) / (2.0 * eps),
                at.vertical_speed_mps,
            );
        }
    }
    #[test]
    fn short_climb_finishes_during_transition() {
        let p = DepartureProfile::new(
            80.0,
            1600.0,
            1.8,
            85.0,
            10.0,
            DepartureOptions {
                target_height_agl_m: 10.0,
                climb_transition_seconds: 20.0,
            },
        )
        .unwrap();
        let end = p.sample(p.duration_seconds()).unwrap();
        near(end.height_agl_m, 10.0);
        assert!(end.vertical_speed_mps < 10.0);
    }
    #[test]
    fn rejects_bad_inputs_and_time() {
        assert!(
            DepartureProfile::new(80.0, 0.0, 1.0, 90.0, 5.0, DepartureOptions::default()).is_err()
        );
        assert!(
            DepartureProfile::new(80.0, 1600.0, 1.0, 5.0, 10.0, DepartureOptions::default())
                .is_err()
        );
        assert!(profile().sample(f64::NAN).is_err());
        assert!(profile().sample(-1.0).is_err());
    }
}
