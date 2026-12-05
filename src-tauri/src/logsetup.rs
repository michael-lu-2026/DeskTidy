use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;

use log::{LevelFilter, Metadata, Record};

pub struct FileLog {
    dir: PathBuf,
}

impl FileLog {
    pub fn init(dir: PathBuf) {
        let _ = std::fs::create_dir_all(&dir);
        purge(&dir);
        let logger = Box::new(FileLog { dir });
        let _ = log::set_boxed_logger(logger);
        let debug = std::env::var("RUST_LOG")
            .map(|v| v.to_ascii_lowercase().contains("debug"))
            .unwrap_or(false);
        log::set_max_level(if debug { LevelFilter::Debug } else { LevelFilter::Info });
    }
}

impl log::Log for FileLog {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.level() <= log::max_level()
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let line = format!(
            "{} {:<5} {}\n",
            crate::util::now_iso(),
            record.level(),
            record.args()
        );
        let path = self.dir.join(format!("desktidy-{}.log", crate::util::day_key()));
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
            let _ = file.write_all(line.as_bytes());
        }
        eprint!("{line}");
    }

    fn flush(&self) {}
}

fn purge(dir: &std::path::Path) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let cutoff = std::time::SystemTime::now() - std::time::Duration::from_secs(7 * 24 * 3600);
    for entry in rd.flatten() {
        let path = entry.path();
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .map(|t| t < cutoff)
            .unwrap_or(false);
        if old {
            let _ = std::fs::remove_file(path);
        }
    }
}
