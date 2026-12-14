use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    pid: u32,
    start_time: String,
    boot_id: String,
}

pub fn write_record(dir: &Path, key: &str, pid: u32) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let record = Record {
        pid,
        start_time: crate::background::proc_start_time(pid).unwrap_or_default(),
        boot_id: crate::background::boot_id(),
    };
    let text = serde_json::to_string(&record).map_err(io::Error::other)?;
    std::fs::write(dir.join(format!("{key}.json")), text)
}

pub fn remove_record(dir: &Path, key: &str) {
    let _ = std::fs::remove_file(dir.join(format!("{key}.json")));
}

pub fn adopt_orphans(dir: &Path) {
    crate::bash::reap_zombies();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Ok(record) = serde_json::from_str::<Record>(&text) {
                if crate::background::identity_matches(
                    record.pid,
                    &record.start_time,
                    &record.boot_id,
                ) {
                    crate::bash::kill_group(record.pid);
                    crate::bash::reap_group(record.pid);
                }
            }
        }
        let _ = std::fs::remove_file(&path);
    }
}

pub fn terminate_group(pid: u32) {
    crate::bash::kill_group(pid);
}
