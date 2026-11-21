//! Optional parity test against an installed, pinned Python OpenAP package.
//! See `tools/openap_oracle.py`. No upstream data is included in this crate.
use openap_rs::{Database, DepartureOptions, DeparturePhase, DepartureProfile};
use serde_json::Value;
use std::{env, fs};

fn assert_subset(expected: &Value, actual: &Value, path: &str) {
    match (expected, actual) {
        (Value::Object(expected), Value::Object(actual)) => {
            for (key, value) in expected {
                let next = format!("{path}.{key}");
                let actual = actual.get(key).unwrap_or_else(|| panic!("missing {next}"));
                assert_subset(value, actual, &next);
            }
        }
        (Value::Array(expected), Value::Array(actual)) => {
            assert_eq!(expected.len(), actual.len(), "array length at {path}");
            for (index, (e, a)) in expected.iter().zip(actual).enumerate() {
                assert_subset(e, a, &format!("{path}[{index}]"));
            }
        }
        (Value::Number(expected), Value::Number(actual)) => {
            let e = expected.as_f64().expect("JSON number");
            let a = actual.as_f64().expect("JSON number");
            assert!(
                (e - a).abs() <= 1e-9 * e.abs().max(1.0),
                "numeric mismatch at {path}: expected {e}, got {a}"
            );
        }
        _ => assert_eq!(expected, actual, "mismatch at {path}"),
    }
}

#[test]
#[ignore = "requires a generated oracle from Python OpenAP 2.6.2; see tools/openap_oracle.py"]
fn python_openap_data_and_wrap_agree() {
    let path = env::var("OPENAP_ORACLE_JSON")
        .expect("set OPENAP_ORACLE_JSON to the generated external oracle");
    let oracle: Value = serde_json::from_slice(&fs::read(path).expect("read oracle JSON"))
        .expect("parse oracle JSON");
    assert_eq!(
        oracle["openap_version"], "2.6.2",
        "oracle must be generated using the pinned upstream version"
    );
    let root = oracle["data_dir"].as_str().expect("oracle data directory");
    let code = oracle["aircraft_type"]
        .as_str()
        .expect("oracle aircraft type");
    let db = Database::open(root).expect("open source data directory");
    let aircraft = db.aircraft(code).expect("load aircraft");
    let actual = serde_json::to_value(aircraft).expect("serialize aircraft");
    assert_subset(&oracle["aircraft"], &actual, "aircraft");
    let wrap = db.wrap(code).expect("load WRAP");
    let methods = [
        ("takeoff_speed", wrap.takeoff_speed().unwrap()),
        ("takeoff_distance", wrap.takeoff_distance().unwrap()),
        ("takeoff_acceleration", wrap.takeoff_acceleration().unwrap()),
        ("initclimb_vcas", wrap.initclimb_vcas().unwrap()),
        ("initclimb_vs", wrap.initclimb_vs().unwrap()),
    ];
    for (name, statistic) in methods {
        assert_subset(
            &oracle["wrap"][name],
            &serde_json::to_value(statistic).unwrap(),
            name,
        );
    }
}

#[test]
#[ignore = "requires data directory from generated oracle; validates all exact upstream type files"]
fn all_upstream_aircraft_and_wrap_files_parse() {
    let path = env::var("OPENAP_ORACLE_JSON").expect("set OPENAP_ORACLE_JSON");
    let oracle: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    let root = std::path::Path::new(oracle["data_dir"].as_str().unwrap());
    let db = Database::open(root).unwrap();
    let mut failures = Vec::new();
    let mut counts = [0, 0];
    for (index, (folder, ext)) in [("aircraft", "yml"), ("wrap", "txt")]
        .into_iter()
        .enumerate()
    {
        for entry in fs::read_dir(root.join(folder)).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().and_then(|v| v.to_str()) != Some(ext) {
                continue;
            }
            let Some(code) = path.file_stem().and_then(|v| v.to_str()) else {
                continue;
            };
            if code.starts_with('_') {
                continue;
            }
            counts[index] += 1;
            let result = if index == 0 {
                db.aircraft(code).map(|_| ())
            } else {
                db.wrap_with_synonyms(code, false).map(|_| ())
            };
            if let Err(error) = result {
                failures.push(format!("{folder}/{code}: {error}"));
            }
        }
    }
    eprintln!(
        "Checked {} aircraft and {} WRAP files",
        counts[0], counts[1]
    );
    assert!(
        counts[0] > 0 && counts[1] > 0,
        "empty upstream data directories"
    );
    assert!(
        failures.is_empty(),
        "{} upstream files failed:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
#[ignore = "requires a generated upstream oracle and installed OpenAP data"]
fn departure_profile_uses_upstream_a320_statistics() {
    let path = env::var("OPENAP_ORACLE_JSON").expect("set OPENAP_ORACLE_JSON");
    let oracle: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    let db = Database::open(oracle["data_dir"].as_str().unwrap()).unwrap();
    let wrap = db.wrap(oracle["aircraft_type"].as_str().unwrap()).unwrap();
    let profile = DepartureProfile::from_wrap(&wrap, DepartureOptions::default()).unwrap();
    let lift = profile.sample(profile.roll_duration_seconds()).unwrap();
    let speed = oracle["wrap"]["takeoff_speed"]["default"].as_f64().unwrap();
    let distance = oracle["wrap"]["takeoff_distance"]["default"]
        .as_f64()
        .unwrap()
        * 1000.0;
    assert!((lift.ground_speed_mps - speed).abs() < 1e-8);
    assert!((lift.distance_m - distance).abs() < 1e-8);
    let finish = profile.sample(profile.duration_seconds()).unwrap();
    assert_eq!(finish.phase, DeparturePhase::ProfileComplete);
    assert!((finish.height_agl_m - 1000.0).abs() < 1e-8);
}
