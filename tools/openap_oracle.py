#!/usr/bin/env python3
"""Emit an external, pinned Python OpenAP oracle for the Rust parity test.

Install openap==2.6.2 in an isolated virtualenv, then run:
  python tools/openap_oracle.py --output /tmp/openap-a320-oracle.json
  OPENAP_ORACLE_JSON=/tmp/openap-a320-oracle.json cargo test --test upstream_parity -- --ignored
The output contains upstream values and remains outside the repository. The Rust
parser reads the very same installed package's original data files.
"""
import argparse
import hashlib
import json
from importlib import metadata
from pathlib import Path

import openap

VERSION = '2.6.2'
METHODS = ('takeoff_speed', 'takeoff_distance', 'takeoff_acceleration', 'initclimb_vcas', 'initclimb_vs')

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--aircraft', default='A320')
    args = parser.parse_args()
    installed = metadata.version('openap')
    if installed != VERSION:
        raise SystemExit(f'Expected OpenAP {VERSION}, got {installed}; install the pinned release.')
    code = args.aircraft.upper()
    if not code.isascii() or not code.isalnum() or not 2 <= len(code) <= 8:
        raise SystemExit('Aircraft must be an alphanumeric ICAO type code.')
    data_dir = Path(openap.__file__).resolve().parent / 'data'
    source_files = [data_dir / 'aircraft' / f'{code.lower()}.yml', data_dir / 'wrap' / f'{code.lower()}.txt']
    if not all(p.is_file() for p in source_files):
        raise SystemExit('Exact upstream aircraft and WRAP files are required; aliases are excluded.')
    aircraft = openap.prop.aircraft(code, use_synonym=False)
    # OpenAP derives this compatibility field from the other fields, and the
    # Rust library exposes the original typed fields directly instead.
    aircraft.pop('limits', None)
    wrap = openap.WRAP(code, use_synonym=False)
    payload = {'openap_version': installed, 'aircraft_type': code, 'data_dir': str(data_dir),
               'files_sha256': {str(p.relative_to(data_dir)): hashlib.sha256(p.read_bytes()).hexdigest() for p in source_files},
               'aircraft': aircraft, 'wrap': {m: getattr(wrap, m)() for m in METHODS}}
    # These are the generator's unrounded raw columns, stopping before PRE-CAS.
    import pandas as pd
    from openap.gen import FlightGenerator
    generator = FlightGenerator(ac=code, use_synonym=False)
    payload['initial_climb'] = {}
    payload['full_climb'] = {}
    for dt in (1, 5, 10):
        for cas in (None, 100.0):
            kwargs = {'dt': dt}
            if cas is not None:
                kwargs['cas_const_cl'] = cas / openap.aero.kts
            frame = generator.climb(**kwargs)
            if cas is None:
                payload['full_climb'][str(dt)] = [[None if pd.isna(v) else v for v in row] for row in frame[['t', 'h', 's', 'v', 'vs', 'seg']].itertuples(index=False, name=None)]
            frame = frame[frame.h < 1500 * openap.aero.ft]
            rows = []
            for row in frame[['t', 'h', 's', 'v', 'vs', 'seg']].itertuples(index=False, name=None):
                rows.append([None if pd.isna(value) else value for value in row])
            payload['initial_climb'][f'{dt}:{cas}'] = rows
    # Numpy scalar values must be normalized to built-in JSON types.
    def scalar(value):
        if hasattr(value, 'item'): return value.item()
        raise TypeError(f'Not JSON serializable: {type(value).__name__}')
    args.output.write_text(json.dumps(payload, default=scalar, allow_nan=False, indent=2) + '\n')
    print(f'Wrote external OpenAP {installed} oracle for {code} to {args.output}')

if __name__ == '__main__':
    main()
