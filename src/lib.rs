pub mod core;
pub mod measure;
pub mod pivot;

use clap::Parser;
use serde::Serialize;
use std::path::PathBuf;

use crate::core::MeasurementMode;
use crate::core::placement::SocketSelection;

const LONG_ABOUT: &str = "\
Builds and runs each workload file, measures it with libgreen, and appends one row per \
measurement and socket to <OUTPUT>/measurements.csv. Progress, warnings and errors are \
logged to <OUTPUT>/measurements.log.

Measurement modes:
  process   The whole program run is measured (default).
  internal  Set `libgreen: true` in the workload. Only the code between measure_start() and
            measure_stop() is measured, repeated --internal-runs times.

Metrics are only collected when enabled with their flag. Wall-clock time is always collected.";

const AFTER_LONG_HELP: &str = "\
PLACEMENT:
  --affinity pins the benchmark to the given CPUs. Per-CPU metrics (--cycles, --misses and
  the core part of --cstates) are collected only on those CPUs.
  --sockets selects the sockets whose package metrics (--rapl and the package part of
  --cstates) are collected. Without --affinity, the benchmark is also pinned to all CPUs of
  those sockets. With both, the affinity CPUs must lie inside the selected sockets.
  Results are reported per socket: one CSV row per measurement and socket.
  A workload file may set `sockets:` (\"all\" or a list). The order of precedence is
  test > workload > --sockets.

EXAMPLES:
  green-languages fibonacci.yml --rapl
  green-languages fibonacci.yml -i 10 --rapl --cycles --misses --cstates
  green-languages a.yml b.yml -o results --sockets all --rapl
  green-languages a.yml --sockets 0 --affinity 0,1 --rapl --cycles
  green-languages a.yml --rapl --niceness -5 --cooldown 2000 --no-warnings

Reading hardware counters requires sufficient permissions (root or CAP_PERFMON).";

#[derive(Parser)]
#[command(
    name = "green-languages",
    version,
    about = "Measure energy use and performance counters of programs across languages",
    long_about = LONG_ABOUT,
    after_long_help = AFTER_LONG_HELP
)]
pub struct MeasureCommand {
    /// Workload YAML files to build, run and measure
    #[arg(required = true, num_args = 1.., value_name = "WORKLOAD")]
    pub workloads: Vec<PathBuf>,

    /// Directory for measurements.csv, measurements.log and build artifacts [default: .]
    #[arg(short, long, value_name = "DIR", help_heading = "Execution")]
    pub output: Option<PathBuf>,

    /// Measured repetitions per execution (internal mode only, ignored in process mode)
    #[arg(
        short,
        long,
        default_value = "1",
        value_name = "N",
        help_heading = "Execution"
    )]
    pub internal_runs: usize,

    /// Sleep before each execution, in milliseconds
    #[arg(
        short,
        long,
        default_value = "0",
        value_name = "MS",
        help_heading = "Execution"
    )]
    pub cooldown: u64,

    /// Process niceness, from -20 (highest priority) to 19 (lowest)
    #[arg(
        long,
        value_name = "NICE",
        allow_negative_numbers = true,
        value_parser = clap::value_parser!(i32).range(-20..=19),
        help_heading = "Execution"
    )]
    pub niceness: Option<i32>,

    /// Collect RAPL energy in Joules per socket (pkg, cores, gpu, ram, psys where supported)
    #[arg(long, help_heading = "Metrics")]
    pub rapl: bool,

    /// Collect CPU cycles on each observed CPU
    #[arg(long, help_heading = "Metrics")]
    pub cycles: bool,

    /// Collect L1D, L1I, LLC and branch misses on each observed CPU
    #[arg(long, help_heading = "Metrics")]
    pub misses: bool,

    /// Collect core and package C-state residency counters
    #[arg(long, help_heading = "Metrics")]
    pub cstates: bool,

    /// Pin the benchmark to these CPUs; per-CPU metrics cover only them
    #[arg(
        long,
        value_delimiter = ',',
        value_name = "CPU,...",
        help_heading = "Placement"
    )]
    pub affinity: Option<Vec<usize>>,

    /// Sockets for package metrics: "all" or a list such as 0,1; pins to their CPUs
    /// unless --affinity is given
    #[arg(long, value_name = "all|ID,...", help_heading = "Placement")]
    pub sockets: Option<SocketSelection>,

    /// Do not log warnings (build output, program stderr, topology); errors are still logged
    #[arg(long, help_heading = "Logging")]
    pub no_warnings: bool,
}

#[derive(Debug, Serialize)]
pub struct Measurement {
    pub workload: String,
    pub language: String,
    pub test: String,
    pub niceness: Option<i32>,
    pub affinity: Option<String>,
    pub sockets: Option<String>,
    pub socket: Option<usize>,
    pub mode: MeasurementMode,
    pub internal_run: usize,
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

