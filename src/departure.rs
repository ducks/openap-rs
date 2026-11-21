//! Noise-free climb generation from OpenAP 2.6.2's `FlightGenerator.climb`.
//!
//! This ports the default deterministic discrete-time generator. It is not a
//! flight dynamics model, operational procedure, or geographical trajectory.
use crate::{Error, Result, Wrap};
use serde::{Deserialize, Serialize};

const FT: f64 = 0.3048;
const P0: f64 = 101_325.0;
const RHO0: f64 = 1.225;
const R: f64 = 287.05287;

/// The phase label in an OpenAP trajectory row. Its initial row has no label.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub enum ClimbSegment {
    Takeoff,
    InitialClimb,
    PreCas,
    ConstantCas,
    ConstantMach,
    Cruise,
}

/// OpenAP's raw `t`, `h`, `s`, `v`, `vs`, and `seg` columns in SI units.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
pub struct ClimbRow {
    pub time_s: f64,
    pub altitude_m: f64,
    pub distance_m: f64,
    pub speed_mps: f64,
    pub vertical_speed_mps: f64,
    pub segment: Option<ClimbSegment>,
}

/// Generates the takeoff and initial-climb rows of `FlightGenerator.climb`.
///
/// Uses upstream defaults, no noise and an explicit timestep. Like upstream,
/// altitude begins at zero and distance is scalar; airport elevation, ground
/// track, weather, clearance, and aircraft dynamics are outside this model.
#[derive(Clone, Debug)]
pub struct InitialClimb {
    row: ClimbRow,
    dt: f64,
    takeoff_acceleration: f64,
    liftoff_speed: f64,
    climb_cas: f64,
    climb_vs: f64,
    finished: bool,
    full: Option<ClimbParameters>,
}

#[derive(Clone, Debug)]
struct ClimbParameters {
    mach: f64,
    cruise_m: f64,
    cas_alt_m: f64,
    mach_alt_m: f64,
    pre_cas_vs: f64,
    cas_vs: f64,
    mach_vs: f64,
    cruise_started_s: Option<f64>,
}

/// Noise-free OpenAP `FlightGenerator.climb` using WRAP defaults.
#[derive(Clone, Debug)]
pub struct Climb(InitialClimb);

impl Climb {
    /// `cruise_altitude_ft`, if supplied, follows OpenAP's flight-level rounding.
    pub fn from_wrap(
        wrap: &Wrap,
        dt_seconds: f64,
        cruise_altitude_ft: Option<f64>,
    ) -> Result<Self> {
        let mut inner = InitialClimb::from_wrap(wrap, dt_seconds)?;
        let value = |name| {
            wrap.get(name)
                .map(|v| v.default)
                .ok_or(Error::MissingVariable(name))
        };
        let mach = value("cl_v_mach_const")?;
        let cruise_ft = cruise_altitude_ft.unwrap_or(value("cr_h_mean")? * 1000.0 / FT);
        let cas_alt = value("cl_h_cas_const")? * 1000.0;
        let pre_cas_vs = value("cl_vs_avg_pre_cas")?;
        let cas_vs = value("cl_vs_avg_cas_const")?;
        let mach_vs = value("cl_vs_avg_mach_const")?;
        if ![mach, cruise_ft, cas_alt, pre_cas_vs, cas_vs, mach_vs]
            .iter()
            .all(|x| x.is_finite() && *x > 0.0)
        {
            return Err(Error::InvalidDepartureParameter("climb parameters"));
        }
        let delta = ((0.2 * (inner.climb_cas / 340.293988).powi(2) + 1.0).powf(3.5) - 1.0)
            / ((0.2 * mach.max(0.0001).powi(2) + 1.0).powf(3.5) - 1.0);
        let mach_alt = 288.15 / -0.0065 * (delta.powf(-R * -0.0065 / 9.80665) - 1.0);
        if !mach_alt.is_finite() {
            return Err(Error::InvalidDepartureParameter("crossover altitude"));
        }
        inner.full = Some(ClimbParameters {
            mach,
            cruise_m: (cruise_ft / 100.0).round_ties_even() * 100.0 * FT,
            cas_alt_m: cas_alt,
            mach_alt_m: mach_alt,
            pre_cas_vs,
            cas_vs,
            mach_vs,
            cruise_started_s: None,
        });
        Ok(Self(inner))
    }
}
impl Iterator for Climb {
    type Item = ClimbRow;
    fn next(&mut self) -> Option<Self::Item> {
        self.0.next()
    }
}

impl InitialClimb {
    pub fn from_wrap(wrap: &Wrap, dt_seconds: f64) -> Result<Self> {
        Self::from_wrap_with_cas(wrap, dt_seconds, None)
    }
    /// Override the constant-climb calibrated airspeed in m/s, like OpenAP's
    /// `cas_const_cl` option (which is expressed in knots in Python).
    pub fn from_wrap_with_cas(wrap: &Wrap, dt_seconds: f64, cas_mps: Option<f64>) -> Result<Self> {
        if cas_mps.is_some_and(|cas| !cas.is_finite() || cas <= 0.0) {
            return Err(Error::InvalidDepartureParameter("climb airspeed"));
        }
        let takeoff_acceleration = wrap.takeoff_acceleration()?.default;
        let liftoff_speed = wrap.takeoff_speed()?.default;
        let climb_vs = wrap.initclimb_vs()?.default;
        let climb_cas = cas_mps
            .unwrap_or(
                wrap.get("cl_v_cas_const")
                    .ok_or(Error::MissingVariable("cl_v_cas_const"))?
                    .default,
            )
            .max(liftoff_speed);
        if ![
            dt_seconds,
            takeoff_acceleration,
            liftoff_speed,
            climb_vs,
            climb_cas,
        ]
        .iter()
        .all(|v| v.is_finite() && *v > 0.0)
        {
            return Err(Error::InvalidDepartureParameter("generator parameters"));
        }
        Ok(Self {
            row: ClimbRow {
                time_s: 0.0,
                altitude_m: 0.0,
                distance_m: 0.0,
                speed_mps: 0.0,
                vertical_speed_mps: 0.0,
                segment: None,
            },
            dt: dt_seconds,
            takeoff_acceleration,
            liftoff_speed,
            climb_cas,
            climb_vs,
            finished: false,
            full: None,
        })
    }
}

impl Iterator for InitialClimb {
    type Item = ClimbRow;
    fn next(&mut self) -> Option<ClimbRow> {
        if self.finished {
            return None;
        }
        let result = self.row;
        // At the next row OpenAP changes to PRE-CAS; that phase is not ported yet.
        if self.full.is_none()
            && result.altitude_m + result.vertical_speed_mps * self.dt >= 1500.0 * FT
        {
            self.finished = true;
            return Some(result);
        }
        self.row.time_s += self.dt;
        self.row.distance_m += self.row.speed_mps * self.dt;
        self.row.altitude_m += self.row.vertical_speed_mps * self.dt;
        if self.row.speed_mps < self.liftoff_speed {
            self.row.speed_mps += self.takeoff_acceleration * self.dt;
            self.row.vertical_speed_mps = 0.0;
            self.row.segment = Some(ClimbSegment::Takeoff);
        } else if self.row.altitude_m < 1500.0 * FT
            || self
                .full
                .as_ref()
                .is_some_and(|p| self.row.altitude_m < p.cas_alt_m)
        {
            self.row.speed_mps += 0.5 * self.dt;
            if tas_to_cas(self.row.speed_mps, self.row.altitude_m) >= self.climb_cas {
                self.row.speed_mps = cas_to_tas(self.climb_cas, self.row.altitude_m);
            }
            if self.row.altitude_m < 1500.0 * FT {
                self.row.vertical_speed_mps = self.climb_vs;
                self.row.segment = Some(ClimbSegment::InitialClimb);
            } else if let Some(p) = &self.full {
                self.row.vertical_speed_mps = p.pre_cas_vs;
                self.row.segment = Some(ClimbSegment::PreCas);
            }
        } else if let Some(p) = &mut self.full {
            if self.row.altitude_m < p.mach_alt_m {
                self.row.speed_mps = cas_to_tas(self.climb_cas, self.row.altitude_m);
                self.row.vertical_speed_mps = p.cas_vs;
                self.row.segment = Some(ClimbSegment::ConstantCas);
            } else if self.row.altitude_m < p.cruise_m {
                self.row.speed_mps = mach_to_tas(p.mach, self.row.altitude_m);
                self.row.vertical_speed_mps = p.mach_vs;
                self.row.segment = Some(ClimbSegment::ConstantMach);
            } else {
                self.row.speed_mps = mach_to_tas(p.mach, self.row.altitude_m);
                self.row.vertical_speed_mps = 0.0;
                self.row.segment = Some(ClimbSegment::Cruise);
                let start = *p.cruise_started_s.get_or_insert(self.row.time_s);
                if self.row.time_s - start > 60.0 {
                    self.finished = true;
                }
            }
        }
        Some(result)
    }
}

// OpenAP aero.atmos / tas2cas / cas2tas, with default ISA temperature.
fn atmos(h: f64) -> (f64, f64) {
    let t = (288.15 - 0.0065 * h).max(216.65);
    let rho =
        RHO0 * (t / 288.15).powf(4.256848030018761) * (-(h - 11000.0).max(0.0) / 6341.552161).exp();
    (rho * R * t, rho)
}
fn mach_to_tas(mach: f64, h: f64) -> f64 {
    mach * (1.4 * R * (288.15 - 0.0065 * h).max(216.65)).sqrt()
}
fn tas_to_cas(v: f64, h: f64) -> f64 {
    let (p, rho) = atmos(h);
    let q = p * ((1.0 + rho * v * v / (7.0 * p)).powf(3.5) - 1.0);
    (7.0 * P0 / RHO0 * ((q / P0 + 1.0).powf(2.0 / 7.0) - 1.0)).sqrt()
}
fn cas_to_tas(v: f64, h: f64) -> f64 {
    let (p, rho) = atmos(h);
    let q = P0 * ((1.0 + RHO0 * v * v / (7.0 * P0)).powf(3.5) - 1.0);
    (7.0 * p / rho * ((1.0 + q / p).powf(2.0 / 7.0) - 1.0)).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn airspeed_conversions_roundtrip() {
        for h in [0.0, 457.2, 10000.0] {
            let cas = 120.0;
            assert!((tas_to_cas(cas_to_tas(cas, h), h) - cas).abs() < 1e-9);
        }
    }
    #[test]
    fn generator_follows_step_order() {
        let input = "variable phase description opt min max model params\nto_v_lof to speed 80 70 90 norm 80|5\nto_acc_tof to acceleration 2 1 3 norm 2|1\nic_vs_avg ic rate 10 5 15 norm 10|1\ncl_v_cas_const cl speed 120 100 140 norm 120|1\n";
        let wrap = Wrap::parse(
            "test".into(),
            "test".into(),
            std::path::Path::new("fixture"),
            input,
        )
        .unwrap();
        assert!(InitialClimb::from_wrap(&wrap, 0.0).is_err());
        assert!(InitialClimb::from_wrap_with_cas(&wrap, 1.0, Some(f64::NAN)).is_err());
        let rows: Vec<_> = InitialClimb::from_wrap(&wrap, 1.0).unwrap().collect();
        assert_eq!(rows[0].segment, None);
        assert_eq!(rows[1].speed_mps, 2.0);
        assert_eq!(rows[1].distance_m, 0.0);
        assert_eq!(rows[40].speed_mps, 80.0);
        assert_eq!(rows[41].segment, Some(ClimbSegment::InitialClimb));
        assert_eq!(rows[41].altitude_m, 0.0);
        assert_eq!(rows[42].altitude_m, 10.0);
        assert!(rows.last().unwrap().altitude_m < 1500.0 * FT);
    }
}
