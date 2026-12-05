use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use notify::{RecursiveMode, Watcher};
use tauri::{AppHandle, Emitter, Manager};

use crate::state::DeskState;

pub struct FolderHub {
    watchers: HashMap<String, notify::RecommendedWatcher>,
    tx: Option<Sender<String>>,
}

impl FolderHub {
    pub fn new() -> Self {
        Self {
            watchers: HashMap::new(),
            tx: None,
        }
    }
}

static HUB: std::sync::Mutex<Option<FolderHub>> = std::sync::Mutex::new(None);

pub fn sync(app: &AppHandle) {
    let mut hub = HUB.lock().unwrap();
    let hub = hub.get_or_insert_with(|| {
        let (tx, rx) = mpsc::channel();
        let app2 = app.clone();
        std::thread::spawn(move || debounce(app2, rx));
        let mut created = FolderHub::new();
        created.tx = Some(tx);
        created
    });
    let Some(tx) = hub.tx.clone() else { return };
    let data = app.state::<DeskState>().data_ref_clone();
    let mut wanted: HashMap<String, PathBuf> = HashMap::new();
    if let Some(data) = data {
        for page in data.pages {
            for cat in page.categories {
                for item in cat.items {
                    if item.kind == "folder_mirror" {
                        if let Some(target) = item.target {
                            let path = PathBuf::from(&target);
                            if path.is_dir() {
                                wanted.insert(item.id, path);
                            }
                        }
                    }
                }
            }
        }
    }
    hub.watchers.retain(|id, _| wanted.contains_key(id));
    for (id, path) in wanted {
        if hub.watchers.contains_key(&id) {
            continue;
        }
        let tx = tx.clone();
        let item_id = id.clone();
        let mut watcher = match notify::recommended_watcher(move |res: Result<notify::Event, notify::Error>| {
            if res.is_ok() {
                let _ = tx.send(item_id.clone());
            }
        }) {
            Ok(w) => w,
            Err(err) => {
                log::warn!("无法监听文件夹：{err}");
                continue;
            }
        };
        if watcher.watch(&path, RecursiveMode::Recursive).is_ok() {
            hub.watchers.insert(id, watcher);
        }
    }
}

fn debounce(app: AppHandle, rx: Receiver<String>) {
    let mut pending: HashMap<String, Instant> = HashMap::new();
    loop {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(id) => {
                pending.insert(id, Instant::now());
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        let due: Vec<String> = pending
            .iter()
            .filter(|(_, at)| at.elapsed() >= Duration::from_millis(300))
            .map(|(id, _)| id.clone())
            .collect();
        for id in due {
            pending.remove(&id);
            let _ = app.emit("folder_mirror:updated", serde_json::json!({ "itemId": id }));
        }
    }
}
