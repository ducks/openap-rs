use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Aircraft properties as found in an OpenAP-format aircraft YAML file.
/// Quantities are optional when absent from the supplied source.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Aircraft {
    pub aircraft: String,
    /// Maximum takeoff weight, kg.
    pub mtow: Option<f64>,
    /// Maximum landing weight, kg.
    pub mlw: Option<f64>,
    /// Operating empty weight, kg.
    pub oew: Option<f64>,
    /// Maximum fuel capacity (upstream mfc; units depend on source documentation).
    pub mfc: Option<f64>,
    /// Maximum operating calibrated airspeed, knots (upstream vmo).
    pub vmo: Option<f64>,
    /// Maximum operating Mach (upstream mmo).
    pub mmo: Option<f64>,
    /// Service ceiling, metres.
    pub ceiling: Option<f64>,
    pub fuselage: Option<Fuselage>,
    pub wing: Option<Wing>,
    pub cruise: Option<Cruise>,
    pub engine: Option<Engine>,
    /// Other fields from the source, retained without interpreting them.
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Fuselage {
    pub length: Option<f64>,
    pub height: Option<f64>,
    pub width: Option<f64>,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Wing {
    pub area: Option<f64>,
    pub span: Option<f64>,
    pub mac: Option<f64>,
    pub sweep: Option<f64>,
    #[serde(rename = "t/c")]
    pub thickness_ratio: Option<f64>,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Cruise {
    pub height: Option<f64>,
    pub mach: Option<f64>,
    pub range: Option<f64>,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Engine {
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub mount: Option<String>,
    pub number: Option<u32>,
    pub default: Option<String>,
    pub options: Option<EngineOptions>,
}
/// Upstream uses both lists and subtype-to-engine mappings for this field.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum EngineOptions {
    List(Vec<String>),
    BySubtype(BTreeMap<String, String>),
}
