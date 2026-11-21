//! Optional parity test against an installed, pinned Python OpenAP package.
//! See `tools/openap_oracle.py`. No upstream data is included in this crate.
use openap_rs::{Climb, ClimbSegment, Database, InitialClimb};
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
#[ignore = "requires a generated Python OpenAP 2.6.2 oracle"]
fn initial_climb_matches_python_generator_rows() {
    let path = env::var("OPENAP_ORACLE_JSON").expect("set OPENAP_ORACLE_JSON");
    let oracle: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    let db = Database::open(oracle["data_dir"].as_str().unwrap()).unwrap();
    let wrap = db.wrap(oracle["aircraft_type"].as_str().unwrap()).unwrap();
    for dt in [1, 5, 10] {
        for cas in [None, Some(100.0)] {
            let key = format!("{dt}:{}", if cas.is_some() { "100.0" } else { "None" });
            let expected = oracle["initial_climb"][&key]
                .as_array()
                .expect("oracle trajectory rows");
            let rows: Vec<_> = InitialClimb::from_wrap_with_cas(&wrap, dt as f64, cas)
                .unwrap()
                .collect();
            assert_eq!(rows.len(), expected.len(), "{key}");
            for (index, (row, expected)) in rows.iter().zip(expected).enumerate() {
                for (i, actual) in [
                    row.time_s,
                    row.altitude_m,
                    row.distance_m,
                    row.speed_mps,
                    row.vertical_speed_mps,
                ]
                .into_iter()
                .enumerate()
                {
                    let reference = expected[i].as_f64().unwrap();
                    assert!(
                        (actual - reference).abs() < 1e-7,
                        "{key} row {index} column {i}: {actual} != {reference}"
                    );
                }
                let segment = match row.segment {
                    None => None,
                    Some(ClimbSegment::Takeoff) => Some("TO"),
                    Some(ClimbSegment::InitialClimb) => Some("IC"),
                    Some(ClimbSegment::PreCas) => Some("PRE-CAS"),
                    Some(ClimbSegment::ConstantCas) => Some("CAS"),
                    Some(ClimbSegment::ConstantMach) => Some("MACH"),
                    Some(ClimbSegment::Cruise) => Some("CR"),
                };
                assert_eq!(segment, expected[5].as_str(), "{key} row {index}");
            }
        }
    }
}

#[test]
#[ignore = "requires a generated Python OpenAP 2.6.2 oracle"]
fn full_climb_matches_python_generator_rows() {
    let path = env::var("OPENAP_ORACLE_JSON").expect("set OPENAP_ORACLE_JSON");
    let oracle: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    let db = Database::open(oracle["data_dir"].as_str().unwrap()).unwrap();
    let wrap = db.wrap(oracle["aircraft_type"].as_str().unwrap()).unwrap();
    for dt in [1, 5, 10] {
        let key = dt.to_string();
        let expected = oracle["full_climb"][&key].as_array().expect("oracle rows");
        let actual: Vec<_> = Climb::from_wrap(&wrap, dt as f64, None).unwrap().collect();
        assert_eq!(actual.len(), expected.len(), "dt={dt}");
        for (i, (row, expected)) in actual.iter().zip(expected).enumerate() {
            for (col, value) in [
                row.time_s,
                row.altitude_m,
                row.distance_m,
                row.speed_mps,
                row.vertical_speed_mps,
            ]
            .into_iter()
            .enumerate()
            {
                let expected_value = expected[col].as_f64().unwrap();
                assert!(
                    (value - expected_value).abs() < 1e-6,
                    "dt={dt} row={i} col={col}: {value} != {expected_value}"
                );
            }
            let segment = match row.segment {
                None => None,
                Some(ClimbSegment::Takeoff) => Some("TO"),
                Some(ClimbSegment::InitialClimb) => Some("IC"),
                Some(ClimbSegment::PreCas) => Some("PRE-CAS"),
                Some(ClimbSegment::ConstantCas) => Some("CAS"),
                Some(ClimbSegment::ConstantMach) => Some("MACH"),
                Some(ClimbSegment::Cruise) => Some("CR"),
            };
            assert_eq!(segment, expected[5].as_str(), "dt={dt} row={i}");
        }
    }
}
