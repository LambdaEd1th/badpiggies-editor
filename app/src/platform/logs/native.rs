use super::Snapshot;
use nsh_engine::logging;
use same_file::Handle;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::{LazyLock, Mutex};

pub fn install(app_id: &str) {
    let mut options = logging::LogOptions::default();
    options.directory = logging::log_dir(app_id);
    // Keep the standalone editor's Info output unless RUST_LOG overrides it.
    options.development = true;
    options.output = Some(Box::new(|record| {
        let _ = writeln!(
            io::stderr().lock(),
            "[{}] {}: {}",
            record.level(),
            record.target(),
            record.args()
        );
    }));
    if logging::install(options) {
        log::info!("Starting Bad Piggies Editor {}", env!("CARGO_PKG_VERSION"));
    }
}

pub fn available() -> bool {
    nsh_core::log_file::path().is_some()
}

#[derive(Default)]
struct Tail {
    file: Option<Handle>,
    start: u64,
    end: u64,
    revision: u64,
}

impl Tail {
    fn refresh(&mut self, path: &Path) -> io::Result<()> {
        let file = match std::fs::File::open(path).and_then(Handle::from_file) {
            Ok(file) => Some(file),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        let end = match &file {
            Some(f) => f.as_file().metadata()?.len(),
            None => 0,
        };
        if self.file != file || self.end != end {
            // A rotation can replace app.log with a file of the same size.
            if self.file != file || end < self.end {
                self.start = 0;
            }
            self.file = file;
            self.end = end;
            self.revision += 1;
        }
        Ok(())
    }

    fn read(&mut self, since: Option<u64>) -> io::Result<Option<Snapshot>> {
        if since == Some(self.revision) {
            return Ok(None);
        }
        let mut bytes = Vec::new();
        if let Some(file) = &mut self.file {
            let start = self.start.max(self.end.saturating_sub(1024 * 1024));
            let file = file.as_file_mut();
            file.seek(SeekFrom::Start(start))?;
            file.take(self.end - start).read_to_end(&mut bytes)?;
        }
        let text = String::from_utf8_lossy(&bytes);
        let mut lines: Vec<_> = text.lines().rev().take(5000).collect();
        lines.reverse();
        Ok(Some(Snapshot {
            revision: self.revision,
            text: lines.join("\n"),
        }))
    }

    fn clear(&mut self) -> Snapshot {
        self.start = self.end;
        self.revision += 1;
        Snapshot {
            revision: self.revision,
            text: String::new(),
        }
    }
}

async fn with_tail<T: Send + 'static>(
    f: impl FnOnce(&mut Tail) -> io::Result<T> + Send + 'static,
) -> Result<T, String> {
    static TAIL: LazyLock<Mutex<Tail>> = LazyLock::new(Mutex::default);
    let path = nsh_core::log_file::path().ok_or("Host has no log file")?;
    nsh_core::element::blocking(move || {
        let mut tail = TAIL.lock().unwrap_or_else(|e| e.into_inner());
        tail.refresh(path)?;
        f(&mut tail)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("{}: {e}", path.display()))
}

pub async fn read(since: Option<u64>) -> Result<Option<Snapshot>, String> {
    with_tail(move |t| t.read(since)).await
}

pub async fn clear() -> Result<Snapshot, String> {
    with_tail(|t| Ok(t.clear())).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn active_log_is_bounded_and_clearing_survives_appends_and_rotation() {
        let dir = std::env::temp_dir().join(format!(
            "bp-log-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("app.log");
        let mut tail = Tail::default();
        tail.refresh(&path).unwrap();
        assert!(tail.read(None).unwrap().unwrap().text.is_empty());
        let original = format!("discard\n{}last\n", "line\n".repeat(4999));
        fs::write(&path, &original).unwrap();
        tail.refresh(&path).unwrap();
        let shown = tail.read(None).unwrap().unwrap();
        assert_eq!(shown.text.lines().count(), 5000);
        assert!(shown.text.starts_with("line\n") && shown.text.ends_with("last"));
        assert!(tail.read(Some(shown.revision)).unwrap().is_none());
        tail.clear();
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
        writeln!(
            fs::OpenOptions::new().append(true).open(&path).unwrap(),
            "new"
        )
        .unwrap();
        tail.refresh(&path).unwrap();
        assert_eq!(tail.read(None).unwrap().unwrap().text, "new");
        tail.clear();
        fs::rename(&path, dir.join("app.1.log")).unwrap();
        fs::write(&path, "x".repeat(tail.end as usize)).unwrap();
        tail.refresh(&path).unwrap();
        assert_eq!(
            tail.read(None).unwrap().unwrap().text.len(),
            original.len() + 4
        );
        drop(tail);
        fs::remove_dir_all(dir).unwrap();
    }
}
