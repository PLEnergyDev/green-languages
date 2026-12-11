use super::topology::Topology;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Command;
use std::str::FromStr;
use thiserror::Error;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(untagged)]
pub enum SocketSelection {
    Keyword(String),
    List(Vec<usize>),
}

impl FromStr for SocketSelection {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        let s = s.trim();
        if s.eq_ignore_ascii_case("all") {
            return Ok(Self::Keyword("all".into()));
        }
        s.split(',')
            .map(|t| {
                t.trim().parse::<usize>().map_err(|_| {
                    format!("invalid socket id '{t}', expected 'all' or a list like 0,1")
                })
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Self::List)
    }
}

#[derive(Debug, Error)]
pub enum PlacementError {
    #[error("invalid sockets value '{0}', expected 'all' or a list of socket ids")]
    InvalidKeyword(String),
    #[error("socket {0} not present (available: {1:?})")]
    UnknownSocket(usize, Vec<usize>),
    #[error("affinity cpu {cpu} is not in socket(s) {sockets:?}")]
    AffinityOutsideSockets { cpu: usize, sockets: Vec<usize> },
    #[error("no sockets detected in sysfs")]
    NoTopology,
}

impl SocketSelection {
    pub fn resolve(&self, topo: &Topology) -> Result<Vec<usize>, PlacementError> {
        if topo.sockets.is_empty() {
            return Err(PlacementError::NoTopology);
        }
        let mut ids = match self {
            Self::Keyword(k) if k.eq_ignore_ascii_case("all") => {
                topo.sockets.keys().copied().collect()
            }
            Self::Keyword(k) => return Err(PlacementError::InvalidKeyword(k.clone())),
            Self::List(l) => {
                if let Some(bad) = l.iter().find(|s| !topo.sockets.contains_key(s)) {
                    return Err(PlacementError::UnknownSocket(
                        *bad,
                        topo.sockets.keys().copied().collect(),
                    ));
                }
                l.clone()
            }
        };
        ids.sort_unstable();
        ids.dedup();
        Ok(ids)
    }
}

/// `affinity`: CPUs the benchmark is pinned to and per-CPU metrics observe.
/// `sockets`: sockets whose package metrics (RAPL, package C-states) are observed.
pub struct Placement {
    pub affinity: Option<Vec<usize>>,
    pub sockets: Option<Vec<usize>>,
}

pub fn join(v: &[usize]) -> String {
    v.iter()
        .map(|x| x.to_string())
        .collect::<Vec<_>>()
        .join(",")
}

pub fn plan(
    selection: Option<&SocketSelection>,
    affinity: Option<&[usize]>,
    topo: &Topology,
) -> Result<Placement, PlacementError> {
    let Some(sel) = selection else {
        return Ok(Placement {
            affinity: affinity.map(<[usize]>::to_vec),
            sockets: None,
        });
    };
    let sockets = sel.resolve(topo)?;
    let socket_cpus = topo.cpus_of(&sockets);
    let affinity = match affinity {
        Some(a) => {
            if let Some(&cpu) = a.iter().find(|c| !socket_cpus.contains(c)) {
                return Err(PlacementError::AffinityOutsideSockets { cpu, sockets });
            }
            a.to_vec()
        }
        None => socket_cpus,
    };
    Ok(Placement {
        affinity: Some(affinity),
        sockets: Some(sockets),
    })
}

/// Environment contract with libgreen. Applied to the child command and, in
/// process mode, to this process just before `measure_start`.
pub struct LgEnv {
    vars: [(&'static str, Option<String>); 4],
}

impl LgEnv {
    pub fn new(metrics: &str, placement: &Placement, output: &Path) -> Self {
        Self {
            vars: [
                ("LG_METRICS", Some(metrics.to_string())),
                ("LG_OUTPUT", Some(output.to_string_lossy().into_owned())),
                ("LG_SOCKETS", placement.sockets.as_deref().map(join)),
                ("LG_CPUS", placement.affinity.as_deref().map(join)),
            ],
        }
    }

    pub fn apply(&self, cmd: &mut Command) {
        for (k, v) in &self.vars {
            match v {
                Some(v) => {
                    cmd.env(k, v);
                }
                None => {
                    cmd.env_remove(k);
                }
            }
        }
    }

    /// # Safety
    /// Must not run concurrently with other threads reading or writing the environment.
    pub unsafe fn install_in_process(&self) {
        for (k, v) in &self.vars {
            match v {
                Some(v) => unsafe { std::env::set_var(k, v) },
                None => unsafe { std::env::remove_var(k) },
            }
        }
    }

    /// # Safety
    /// Same as `install_in_process`.
    pub unsafe fn clear_from_process(&self) {
        for (k, _) in &self.vars {
            unsafe { std::env::remove_var(k) };
        }
    }
}

