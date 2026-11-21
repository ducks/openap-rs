use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path};

/// Empirical WRAP statistics. Bounds are observed statistical estimates, not
/// certified operating limits. The source does not guarantee that its default
/// lies between its minimum and maximum.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct KinematicStatistic {
    pub default: f64,
    pub minimum: f64,
    pub maximum: f64,
    pub statmodel: String,
    pub statmodel_params: Vec<f64>,
}

/// Kinematic data for one aircraft type.
#[derive(Clone, Debug)]
pub struct Wrap {
    /// The requested ICAO type code, in lowercase.
    pub requested_type: String,
    /// The source data type, which may differ when a synonym was resolved.
    pub resolved_type: String,
    values: BTreeMap<String, KinematicStatistic>,
}
impl Wrap {
    pub(crate) fn parse(
        requested_type: String,
        resolved_type: String,
        path: &Path,
        input: &str,
    ) -> Result<Self> {
        let mut values = BTreeMap::new();
        for (idx, line) in input.lines().enumerate() {
            let line = line.trim();
            if line.is_empty()
                || (values.is_empty()
                    && line.trim_start_matches('\u{feff}').starts_with("variable"))
            {
                continue;
            }
            // The description in the third column can contain spaces. The final
            // five fields have fixed meanings, so read from the end of the row.
            let fields: Vec<_> = line.split_whitespace().collect();
            let invalid = |message: String| Error::Malformed {
                path: path.to_owned(),
                line: idx + 1,
                message,
            };
            if fields.len() < 8 {
                return Err(invalid(
                    "expected variable, phase, description, and five value fields".into(),
                ));
            }
            let n = fields.len();
            let parse = |raw: &str| -> Result<f64> {
                let value: f64 = raw
                    .parse()
                    .map_err(|_| invalid(format!("invalid numeric value {raw:?}")))?;
                if !value.is_finite() {
                    return Err(invalid(format!("non-finite numeric value {raw:?}")));
                }
                Ok(value)
            };
            let result = KinematicStatistic {
                default: parse(fields[n - 5])?,
                minimum: parse(fields[n - 4])?,
                maximum: parse(fields[n - 3])?,
                statmodel: fields[n - 2].to_owned(),
                statmodel_params: fields[n - 1]
                    .split('|')
                    .map(parse)
                    .collect::<Result<Vec<_>>>()?,
            };
            if values.insert(fields[0].into(), result).is_some() {
                return Err(invalid(format!("duplicate variable {:?}", fields[0])));
            }
        }
        if values.is_empty() {
            return Err(Error::Malformed {
                path: path.to_owned(),
                line: 1,
                message: "no kinematic records".into(),
            });
        }
        Ok(Self {
            requested_type,
            resolved_type,
            values,
        })
    }
    /// Retrieve any raw WRAP statistic by its source variable name.
    pub fn get(&self, variable: &str) -> Option<&KinematicStatistic> {
        self.values.get(variable)
    }
    fn required(&self, variable: &'static str) -> Result<&KinematicStatistic> {
        self.get(variable).ok_or(Error::MissingVariable(variable))
    }
    /// Liftoff speed, metres per second.
    pub fn takeoff_speed(&self) -> Result<&KinematicStatistic> {
        self.required("to_v_lof")
    }
    /// Takeoff distance, kilometres.
    pub fn takeoff_distance(&self) -> Result<&KinematicStatistic> {
        self.required("to_d_tof")
    }
    /// Mean takeoff acceleration, metres per second squared.
    pub fn takeoff_acceleration(&self) -> Result<&KinematicStatistic> {
        self.required("to_acc_tof")
    }
    /// Initial climb mean calibrated airspeed, metres per second.
    pub fn initclimb_vcas(&self) -> Result<&KinematicStatistic> {
        self.required("ic_va_avg")
    }
    /// Initial climb vertical rate, metres per second.
    pub fn initclimb_vs(&self) -> Result<&KinematicStatistic> {
        self.required("ic_vs_avg")
    }
}
