use crate::{Aircraft, Error, Result, Wrap};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

const MAX_FILE_BYTES: u64 = 10 * 1024 * 1024;

/// An OpenAP-compatible `data` directory supplied by the caller.
#[derive(Clone, Debug)]
pub struct Database {
    root: PathBuf,
}
impl Database {
    /// Open a data root containing `aircraft/` and `wrap/` directories.
    /// The directories are checked when their data is requested.
    pub fn open(root: impl AsRef<Path>) -> Result<Self> {
        let root = root.as_ref();
        if !root.is_dir() {
            return Err(Error::InvalidDataDirectory(root.to_owned()));
        }
        Ok(Self {
            root: root.to_owned(),
        })
    }
    /// Load an exact type code. As in OpenAP's aircraft lookup, this does not
    /// resolve aliases by default.
    pub fn aircraft(&self, code: &str) -> Result<Aircraft> {
        self.aircraft_with_synonyms(code, false)
    }
    /// Load aircraft properties, optionally resolving the aircraft synonym map.
    pub fn aircraft_with_synonyms(&self, code: &str, synonyms: bool) -> Result<Aircraft> {
        let requested = normalize(code)?;
        let resolved = self.resolve("aircraft", "yml", &requested, synonyms)?;
        let path = self.root.join("aircraft").join(format!("{resolved}.yml"));
        let input = read_file(&path)?;
        serde_yaml::from_str(&input).map_err(|source| Error::AircraftYaml { path, source })
    }
    /// Load WRAP statistics, resolving aliases by default as OpenAP does.
    /// Examine `resolved_type` on the result to see whether an alias was used.
    pub fn wrap(&self, code: &str) -> Result<Wrap> {
        self.wrap_with_synonyms(code, true)
    }
    /// Load WRAP statistics, optionally resolving the separate WRAP synonym map.
    pub fn wrap_with_synonyms(&self, code: &str, synonyms: bool) -> Result<Wrap> {
        let requested = normalize(code)?;
        let resolved = self.resolve("wrap", "txt", &requested, synonyms)?;
        let path = self.root.join("wrap").join(format!("{resolved}.txt"));
        let input = read_file(&path)?;
        Wrap::parse(requested, resolved, &path, &input)
    }
    fn resolve(
        &self,
        kind: &'static str,
        extension: &str,
        requested: &str,
        synonyms: bool,
    ) -> Result<String> {
        let folder = self.root.join(kind);
        if folder.join(format!("{requested}.{extension}")).is_file() {
            return Ok(requested.to_owned());
        }
        if synonyms {
            let path = folder.join("_synonym.csv");
            match read_file(&path) {
                Ok(input) => {
                    for (i, line) in input.lines().enumerate() {
                        let line = line.trim();
                        if line.is_empty()
                            || (i == 0 && line.trim_start_matches('\u{feff}') == "orig,new")
                        {
                            continue;
                        }
                        let Some((orig, mapped)) = line.split_once(',') else {
                            return Err(Error::Malformed {
                                path: path.clone(),
                                line: i + 1,
                                message: "expected orig,new".into(),
                            });
                        };
                        if orig.trim().eq_ignore_ascii_case(requested) {
                            let mapped =
                                normalize(mapped.trim()).map_err(|_| Error::Malformed {
                                    path: path.clone(),
                                    line: i + 1,
                                    message: "invalid synonym target".into(),
                                })?;
                            if folder.join(format!("{mapped}.{extension}")).is_file() {
                                return Ok(mapped);
                            }
                            break;
                        }
                    }
                }
                Err(Error::Io { source, .. }) if source.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
        }
        Err(Error::UnknownAircraft {
            kind,
            code: requested.to_owned(),
        })
    }
}
fn normalize(code: &str) -> Result<String> {
    // Type codes become filenames, so reject separators, whitespace and traversal.
    if !(2..=8).contains(&code.len()) || !code.bytes().all(|c| c.is_ascii_alphanumeric()) {
        return Err(Error::InvalidTypeCode(code.to_owned()));
    }
    Ok(code.to_ascii_lowercase())
}
fn read_file(path: &Path) -> Result<String> {
    let file = fs::File::open(path).map_err(|source| Error::Io {
        path: path.to_owned(),
        source,
    })?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|source| Error::Io {
            path: path.to_owned(),
            source,
        })?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(Error::FileTooLarge(path.to_owned()));
    }
    String::from_utf8(bytes).map_err(|error| Error::Io {
        path: path.to_owned(),
        source: std::io::Error::new(std::io::ErrorKind::InvalidData, error),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EngineOptions;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "openap-rs-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(path.join("aircraft")).unwrap();
            fs::create_dir_all(path.join("wrap")).unwrap();
            Self(path)
        }
        fn write(&self, path: &str, contents: &str) {
            fs::write(self.0.join(path), contents).unwrap();
        }
        fn db(&self) -> Database {
            Database::open(&self.0).unwrap()
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    // Deliberately invented fixtures; no upstream data is redistributed.
    const AIRCRAFT: &str = "aircraft: Example A\nmtow: 50100\nmlw: 44000\noew: 32000\nmfc: null\nvmo: 300\nmmo: 0.8\nceiling: 12000\nfuselage:\n  length: 25\n  height: 4\n  width: 3\nwing:\n  area: 110\n  span: 30\n  mac: 3\n  sweep: 22\n  t/c: null\ncruise:\n  height: 9000\n  mach: 0.7\n  range: 2000\nengine:\n  type: turbofan\n  number: 2\n  default: Example engine\n  options:\n    Example-A: Example engine\npax:\n  max: 100\n";
    const WRAP: &str = "variable flight phase name opt min max model parameters\nto_v_lof takeoff liftoff speed 80 70 90 norm 80|5\nto_d_tof takeoff takeoff distance 2 1 3 gamma 1|2|3\nto_acc_tof takeoff average acceleration 2.1 1.5 2.7 norm 2.1|0.5\nic_va_avg initial_climb average air speed 82 75 90 norm 82|5\nic_vs_avg initial_climb mean vertical rate 10 6 15 norm 10|2\ncr_h_init cruise a statistical record 12.52 10 12.47 norm 12|1\n";
    #[test]
    fn parses_aircraft_and_wrap_stats_with_separate_aliases() {
        let f = Fixture::new();
        f.write("aircraft/ab12.yml", AIRCRAFT);
        f.write("wrap/ab12.txt", WRAP);
        f.write("aircraft/_synonym.csv", "orig,new\nzz99,ab12\n");
        f.write("wrap/_synonym.csv", "orig,new\nxx99,ab12\n");
        let db = f.db();
        let a = db.aircraft("AB12").unwrap();
        assert_eq!(a.aircraft, "Example A");
        assert_eq!(a.mtow, Some(50100.0));
        assert!(matches!(
            a.engine.unwrap().options,
            Some(EngineOptions::BySubtype(_))
        ));
        assert!(a.extra.contains_key("pax"));
        let wrap = db.wrap("XX99").unwrap();
        assert_eq!(
            (&*wrap.requested_type, &*wrap.resolved_type),
            ("xx99", "ab12")
        );
        assert_eq!(wrap.takeoff_speed().unwrap().default, 80.0);
        assert_eq!(
            wrap.takeoff_distance().unwrap().statmodel_params,
            vec![1.0, 2.0, 3.0]
        );
        assert_eq!(wrap.initclimb_vs().unwrap().maximum, 15.0);
        assert_eq!(wrap.get("cr_h_init").unwrap().default, 12.52);
        assert!(matches!(
            db.aircraft("ZZ99"),
            Err(Error::UnknownAircraft { .. })
        ));
        assert_eq!(
            db.aircraft_with_synonyms("ZZ99", true).unwrap().aircraft,
            "Example A"
        );
        assert!(matches!(
            db.wrap_with_synonyms("XX99", false),
            Err(Error::UnknownAircraft { .. })
        ));
    }
    #[test]
    fn supports_list_engine_options_and_missing_values() {
        let f = Fixture::new();
        f.write(
            "aircraft/ab12.yml",
            "aircraft: Example B\nengine:\n  options: [Engine A, Engine B]\n",
        );
        let a = f.db().aircraft("AB12").unwrap();
        assert_eq!(a.mtow, None);
        assert!(matches!(a.engine.unwrap().options,Some(EngineOptions::List(v)) if v.len()==2));
    }
    #[test]
    fn rejects_unsafe_codes_and_malformed_data() {
        let f = Fixture::new();
        let db = f.db();
        assert!(matches!(
            db.aircraft("../ab12"),
            Err(Error::InvalidTypeCode(_))
        ));
        f.write("wrap/ab12.txt","variable flight phase name opt min max model parameters\nto_v_lof takeoff liftoff speed NaN 70 90 norm 80|5\n");
        assert!(matches!(
            db.wrap("ab12"),
            Err(Error::Malformed { line: 2, .. })
        ));
        f.write("wrap/ab12.txt","variable flight phase name opt min max model parameters\nto_v_lof takeoff speed 1 2 3 norm 1|2\nto_v_lof takeoff speed 1 2 3 norm 1|2\n");
        assert!(matches!(
            db.wrap("ab12"),
            Err(Error::Malformed { line: 3, .. })
        ));
        f.write("wrap/_synonym.csv", "orig,new\nxx99,../../bad\n");
        assert!(matches!(
            db.wrap("xx99"),
            Err(Error::Malformed { line: 2, .. })
        ));
    }
    #[test]
    fn missing_variable_and_unknown_aircraft_are_distinct() {
        let f = Fixture::new();
        f.write("wrap/ab12.txt","variable flight phase name opt min max model parameters\nto_v_lof takeoff speed 1 2 3 norm 1|2\n");
        let db = f.db();
        let wrap = db.wrap("ab12").unwrap();
        assert!(matches!(
            wrap.initclimb_vs(),
            Err(Error::MissingVariable("ic_vs_avg"))
        ));
        assert!(matches!(
            db.aircraft("notfound"),
            Err(Error::UnknownAircraft {
                kind: "aircraft",
                ..
            })
        ));
    }
}
