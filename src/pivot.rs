use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Deserialize)]
pub struct RawSample {
    pub ended: i64,
    pub metric: String,
    pub socket: Option<usize>,
    #[allow(dead_code)]
    pub cpu: Option<usize>,
    pub value: String,
}

#[derive(Debug, Default, Clone)]
pub struct RawMeasurement {
    pub socket: Option<usize>,
    pub time: Option<u64>,
    pub pkg: Option<f64>,
    pub cores: Option<f64>,
    pub gpu: Option<f64>,
    pub ram: Option<f64>,
    pub psys: Option<f64>,
    pub cycles: Option<u64>,
    pub l1d_misses: Option<u64>,
    pub l1i_misses: Option<u64>,
    pub llc_misses: Option<u64>,
    pub branch_misses: Option<u64>,
    pub c1_core_residency: Option<u64>,
    pub c3_core_residency: Option<u64>,
    pub c6_core_residency: Option<u64>,
    pub c7_core_residency: Option<u64>,
    pub c2_pkg_residency: Option<u64>,
    pub c3_pkg_residency: Option<u64>,
    pub c6_pkg_residency: Option<u64>,
    pub c8_pkg_residency: Option<u64>,
    pub c10_pkg_residency: Option<u64>,
    pub ended: i64,
}

fn add_u64(slot: &mut Option<u64>, v: &str) -> Result<(), String> {
    let n: u64 = v.parse().map_err(|_| format!("invalid integer '{v}'"))?;
    *slot = Some(slot.unwrap_or(0) + n);
    Ok(())
}

fn add_f64(slot: &mut Option<f64>, v: &str) -> Result<(), String> {
    let n: f64 = v.parse().map_err(|_| format!("invalid float '{v}'"))?;
    *slot = Some(slot.unwrap_or(0.0) + n);
    Ok(())
}

impl RawMeasurement {
    fn apply(&mut self, metric: &str, v: &str) -> Result<(), String> {
        match metric {
            "pkg" => add_f64(&mut self.pkg, v),
            "cores" => add_f64(&mut self.cores, v),
            "gpu" => add_f64(&mut self.gpu, v),
            "ram" => add_f64(&mut self.ram, v),
            "psys" => add_f64(&mut self.psys, v),
            "cycles" => add_u64(&mut self.cycles, v),
            "l1d_misses" => add_u64(&mut self.l1d_misses, v),
            "l1i_misses" => add_u64(&mut self.l1i_misses, v),
            "llc_misses" => add_u64(&mut self.llc_misses, v),
            "branch_misses" => add_u64(&mut self.branch_misses, v),
            "c1_core_residency" => add_u64(&mut self.c1_core_residency, v),
            "c3_core_residency" => add_u64(&mut self.c3_core_residency, v),
            "c6_core_residency" => add_u64(&mut self.c6_core_residency, v),
            "c7_core_residency" => add_u64(&mut self.c7_core_residency, v),
            "c2_pkg_residency" => add_u64(&mut self.c2_pkg_residency, v),
            "c3_pkg_residency" => add_u64(&mut self.c3_pkg_residency, v),
            "c6_pkg_residency" => add_u64(&mut self.c6_pkg_residency, v),
            "c8_pkg_residency" => add_u64(&mut self.c8_pkg_residency, v),
            "c10_pkg_residency" => add_u64(&mut self.c10_pkg_residency, v),
            other => Err(format!("unknown metric '{other}'")),
        }
    }
}

/// One row per (measurement, socket), ordered by `ended` then socket. Per-CPU
/// samples are summed within their socket. `time` is global and is copied to
/// every socket row of its measurement.
pub fn pivot(samples: Vec<RawSample>) -> Result<Vec<RawMeasurement>, String> {
    let mut rows: BTreeMap<(i64, Option<usize>), RawMeasurement> = BTreeMap::new();
    let mut times: BTreeMap<i64, u64> = BTreeMap::new();

    for s in samples {
        if s.metric == "time" {
            let t = s
                .value
                .parse()
                .map_err(|_| format!("invalid time '{}'", s.value))?;
            times.insert(s.ended, t);
            continue;
        }
        let row = rows
            .entry((s.ended, s.socket))
            .or_insert_with(|| RawMeasurement {
                socket: s.socket,
                ended: s.ended,
                ..Default::default()
            });
        row.apply(&s.metric, &s.value)?;
    }

    for &ended in times.keys() {
        if !rows.keys().any(|(e, _)| *e == ended) {
            rows.insert(
                (ended, None),
                RawMeasurement {
                    ended,
                    ..Default::default()
                },
            );
        }
    }
    for ((ended, _), row) in rows.iter_mut() {
        row.time = times.get(ended).copied();
    }
    Ok(rows.into_values().collect())
}
