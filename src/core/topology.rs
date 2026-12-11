use std::collections::BTreeMap;
use std::fs;
use std::io;

#[derive(Default)]
pub struct Topology {
    pub sockets: BTreeMap<usize, Vec<usize>>,
}

impl Topology {
    pub fn detect() -> io::Result<Self> {
        let mut sockets: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for entry in fs::read_dir("/sys/devices/system/cpu")? {
            let name = entry?.file_name().to_string_lossy().into_owned();
            let Some(id) = name
                .strip_prefix("cpu")
                .and_then(|s| s.parse::<usize>().ok())
            else {
                continue;
            };
            let path = format!("/sys/devices/system/cpu/cpu{id}/topology/physical_package_id");
            if let Ok(s) = fs::read_to_string(path)
                && let Ok(sock) = s.trim().parse()
            {
                sockets.entry(sock).or_default().push(id);
            }
        }
        for v in sockets.values_mut() {
            v.sort_unstable();
        }
        Ok(Self { sockets })
    }

    pub fn cpus_of(&self, sockets: &[usize]) -> Vec<usize> {
        let mut v: Vec<usize> = sockets
            .iter()
            .filter_map(|s| self.sockets.get(s))
            .flatten()
            .copied()
            .collect();
        v.sort_unstable();
        v
    }
}
