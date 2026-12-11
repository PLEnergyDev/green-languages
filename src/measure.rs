use crate::MeasureCommand;
use crate::core::placement::{Placement, SocketSelection, join, plan};
use crate::core::workload::PreparedCommand;
use crate::core::topology::Topology;
use crate::core::util::Measurement;
use crate::core::{MeasurementMode, Workload, WorkloadResult, Test};
use crate::pivot::{RawSample, pivot};
use csv::WriterBuilder;
use log::{error, info, warn};
use std::fs::{self, OpenOptions};
use std::path::PathBuf;
use std::process::Output;

struct RunConfig {
    internal_runs: usize,
    cooldown: u64,
    metrics: String,
    output_dir: PathBuf,
    affinity: Option<Vec<usize>>,
    sockets: Option<SocketSelection>,
    niceness: Option<i32>,
    warnings: bool,
    topo: Topology,
}

impl MeasureCommand {
    pub fn metrics_string(&self) -> String {
        let mut metrics = vec![];
        if self.rapl {
            metrics.push("rapl");
        }
        if self.cycles {
            metrics.push("cycles");
        }
        if self.misses {
            metrics.push("misses");
        }
        if self.cstates {
            metrics.push("cstates");
        }
        metrics.join(",")
    }

    pub fn handle(args: Self) -> Result<(), Box<dyn std::error::Error>> {
        let output_dir = args.output.clone().unwrap_or_else(|| PathBuf::from("."));
        std::fs::create_dir_all(&output_dir)?;

        let warnings = !args.no_warnings;
        let topo = Topology::detect().unwrap_or_else(|e| {
            if warnings {
                warn!("Cannot read CPU topology: {}", e);
            }
            Topology::default()
        });

        let cfg = RunConfig {
            internal_runs: args.internal_runs,
            cooldown: args.cooldown,
            metrics: args.metrics_string(),
            output_dir,
            affinity: args.affinity.clone(),
            sockets: args.sockets.clone(),
            niceness: args.niceness,
            warnings,
            topo,
        };

        for workload_path_str in &args.workloads {
            let workload_path = workload_path_str.as_path();
            let mut workload = Workload::try_from(workload_path)?;

            let mut tests = Test::iterate_from_file(workload_path)?.peekable();

            if tests.peek().is_none() {
                if let Err(err) = Self::process_test(&cfg, &mut workload, Test::default()) {
                    error!("{}", err);
                }
            } else {
                for (test_index, test_result) in tests.enumerate() {
                    let mut test = test_result?;
                    if test.name.is_none() {
                        test.name = Some((test_index + 1).to_string());
                    }
                    if let Err(err) = Self::process_test(&cfg, &mut workload, test) {
                        error!("{}", err);
                    }
                }
            }
        }

        Ok(())
    }

    fn verify_output(
        cfg: &RunConfig,
        workload: &mut Workload,
        test: &Test,
    ) -> Result<(), Box<dyn std::error::Error>> {
        match workload.verify_test(test, cfg.internal_runs, &cfg.output_dir) {
            Ok(WorkloadResult::Success { out, err }) => {
                if !out.trim().is_empty() {
                    info!("    Verification output:\n{}", out.trim());
                }
                if !err.trim().is_empty() {
                    info!("    Verification stderr:\n{}", err.trim());
                }
                Ok(())
            }
            Ok(WorkloadResult::Failed {
                exit_code,
                out,
                err,
            }) => {
                if !err.trim().is_empty() {
                    error!("    Verification failed:\n{}", err.trim());
                }
                if !out.trim().is_empty() {
                    error!("    Verification output:\n{}", out.trim());
                }
                Err(format!("Verification failed with exit code {}", exit_code).into())
            }
            Err(err) => Err(format!("Verification error: {}", err).into()),
        }
    }

    fn process_test(
        cfg: &RunConfig,
        workload: &mut Workload,
        mut test: Test,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let test_name = test.name.clone().unwrap();

        let mode = if workload.libgreen.unwrap_or(false) {
            MeasurementMode::Internal
        } else {
            MeasurementMode::Process
        };

        // Precedence: test > workload > CLI.
        let selection = test
            .sockets
            .clone()
            .or_else(|| workload.sockets.clone())
            .or_else(|| cfg.sockets.clone());
        let placement = plan(selection.as_ref(), cfg.affinity.as_deref(), &cfg.topo)?;

        let affinity_str = placement
            .affinity
            .as_deref()
            .map(join)
            .unwrap_or_else(|| "-".to_string());
        let sockets_str = placement
            .sockets
            .as_deref()
            .map(join)
            .unwrap_or_else(|| "-".to_string());
        let niceness_str = cfg
            .niceness
            .map(|n| n.to_string())
            .unwrap_or_else(|| "-".to_string());

        info!(
            "[{} | {} | {} | {} | {}@{} | sockets {}]",
            workload.language,
            workload.name,
            test_name,
            mode,
            niceness_str,
            affinity_str,
            sockets_str
        );
        info!("  Build started");

        match workload.build_test(&mut test, &cfg.output_dir) {
            Ok(WorkloadResult::Success { out, err }) => {
                info!("  Build success");
                if !out.trim().is_empty() {
                    info!("  Build output:\n{}", out.trim());
                }
                if cfg.warnings && !err.trim().is_empty() {
                    warn!("  Build warnings:\n{}", err.trim());
                }
            }
            Ok(WorkloadResult::Failed {
                exit_code,
                out,
                err,
            }) => {
                if !err.trim().is_empty() {
                    error!("  Build stderr:\n{}", err.trim());
                }
                if !out.trim().is_empty() {
                    error!("  Build stdout:\n{}", out.trim());
                }
                return Err(format!("Build failed with exit code {}", exit_code).into());
            }
            Err(err) => {
                return Err(format!("Build error: {}", err).into());
            }
        }

        info!("  Test started ({} internal runs)", cfg.internal_runs);
        Self::measure(cfg, workload, &test, &placement)?;
        info!("  Test completed");

        Ok(())
    }

    fn validate_output(output: &Output, warnings: bool) -> Result<(), Box<dyn std::error::Error>> {
        if !output.status.success() {
            let exit_code = output.status.code().unwrap_or(-1);
            let stderr = String::from_utf8_lossy(&output.stderr);
            if !stderr.trim().is_empty() {
                error!("    Execution stderr:\n{}", stderr.trim());
            }
            return Err(format!("Execution failed with exit code {}", exit_code).into());
        }
        let stderr = String::from_utf8_lossy(&output.stderr);
        if warnings && !stderr.trim().is_empty() {
            warn!("    Execution warnings:\n{}", stderr.trim());
        }
        Ok(())
    }

    fn write_measurements(
        cfg: &RunConfig,
        workload: &Workload,
        test: &Test,
        mode: MeasurementMode,
        placement: &Placement,
        measurement_path: &PathBuf,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let affinity_str = placement.affinity.as_deref().map(join);
        let sockets_str = placement.sockets.as_deref().map(join);

        let mut reader = csv::Reader::from_path(measurement_path)?;
        let samples = reader
            .deserialize::<RawSample>()
            .collect::<Result<Vec<_>, _>>()?;
        let rows = pivot(samples)?;

        let csv_path = cfg.output_dir.join("measurements.csv");
        let file_exists = csv_path.exists();
        let out_file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&csv_path)?;
        let mut writer = WriterBuilder::new()
            .has_headers(!file_exists)
            .from_writer(out_file);

        let mut internal_run = 0usize;
        let mut last_ended: Option<i64> = None;
        for raw in rows {
            if last_ended != Some(raw.ended) {
                internal_run += 1;
                last_ended = Some(raw.ended);
            }
            writer.serialize(crate::Measurement {
                workload: workload.name.clone(),
                language: workload.language.to_string(),
                test: test.name.clone().unwrap_or_default(),
                niceness: cfg.niceness,
                affinity: affinity_str.clone(),
                sockets: sockets_str.clone(),
                socket: raw.socket,
                mode,
                internal_run,
                time: raw.time,
                pkg: raw.pkg,
                cores: raw.cores,
                gpu: raw.gpu,
                ram: raw.ram,
                psys: raw.psys,
                cycles: raw.cycles,
                l1d_misses: raw.l1d_misses,
                l1i_misses: raw.l1i_misses,
                llc_misses: raw.llc_misses,
                branch_misses: raw.branch_misses,
                c1_core_residency: raw.c1_core_residency,
                c3_core_residency: raw.c3_core_residency,
                c6_core_residency: raw.c6_core_residency,
                c7_core_residency: raw.c7_core_residency,
                c2_pkg_residency: raw.c2_pkg_residency,
                c3_pkg_residency: raw.c3_pkg_residency,
                c6_pkg_residency: raw.c6_pkg_residency,
                c8_pkg_residency: raw.c8_pkg_residency,
                c10_pkg_residency: raw.c10_pkg_residency,
                ended: raw.ended,
            })?;
        }

        writer.flush()?;
        fs::remove_file(measurement_path)?;
        Ok(())
    }

    fn measure(
        cfg: &RunConfig,
        workload: &mut Workload,
        test: &Test,
        placement: &Placement,
    ) -> Result<(), Box<dyn std::error::Error>> {
        if cfg.cooldown > 0 {
            info!("    Cooldown {}ms", cfg.cooldown);
            std::thread::sleep(std::time::Duration::from_millis(cfg.cooldown));
        }

        info!("    Execution started");

        let PreparedCommand {
            mut command,
            lg_env,
            measurement_path,
            mode,
        } = workload.exec_command(
            test,
            cfg.internal_runs,
            &cfg.metrics,
            &cfg.output_dir,
            placement,
            cfg.niceness,
        )?;
        let mut child = command.spawn()?;

        let output = match mode {
            MeasurementMode::Process => {
                unsafe { lg_env.install_in_process() };
                let context = Measurement::start();
                unsafe { lg_env.clear_from_process() };
                let Some(_context) = context else {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("libgreen failed to start the measurement".into());
                };
                child.wait_with_output()?
            }
            MeasurementMode::Internal => child.wait_with_output()?,
        };

        if let Err(err) = Self::validate_output(&output, cfg.warnings) {
            let _ = fs::remove_file(&measurement_path);
            return Err(err);
        }

        if let Err(err) = Self::verify_output(cfg, workload, test) {
            let _ = fs::remove_file(&measurement_path);
            return Err(err);
        }

        if measurement_path.exists() {
            if let Err(e) =
                Self::write_measurements(cfg, workload, test, mode, placement, &measurement_path)
            {
                error!("    Failed to write measurements: {}", e);
            }
        } else {
            error!(
                "    No measurements were produced{}",
                if cfg.warnings {
                    ""
                } else {
                    " (libgreen diagnostics are hidden by --no-warnings)"
                }
            );
        }

        info!("    Execution completed");

        Ok(())
    }
}

