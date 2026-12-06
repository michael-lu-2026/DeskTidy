use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Paths {
    pub root: PathBuf,
    pub local: PathBuf,
    pub portable: bool,
}

impl Paths {
    pub fn resolve() -> Self {
        let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
        let exe_dir = exe.parent().unwrap_or(Path::new("."));
        if exe_dir.join("portable.flag").exists() {
            let root = exe_dir.join("data");
            return Self {
                root: root.clone(),
                local: root,
                portable: true,
            };
        }
        let appdata = std::env::var("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("."));
        let local = std::env::var("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| appdata.clone());
        Self {
            root: appdata.join("DeskTidy"),
            local: local.join("DeskTidy"),
            portable: false,
        }
    }

    #[cfg(test)]
    pub fn for_root(root: PathBuf) -> Self {
        Self {
            root: root.clone(),
            local: root,
            portable: true,
        }
    }

    pub fn ensure(&self) -> Result<(), String> {
        for dir in [
            self.root.clone(),
            self.local.clone(),
            self.icons(),
            self.custom_icons(),
            self.logs(),
            self.skins(),
            self.backups(),
        ] {
            std::fs::create_dir_all(&dir).map_err(|e| format!("无法创建目录 {}：{e}", dir.display()))?;
        }
        Ok(())
    }

    pub fn data_file(&self) -> PathBuf {
        self.root.join("data.json")
    }
    pub fn settings_file(&self) -> PathBuf {
        self.root.join("settings.json")
    }
    pub fn window_file(&self) -> PathBuf {
        self.root.join("window.json")
    }
    /// 用户手动指定的图标副本（属于用户数据，不会被缓存清理）
    pub fn custom_icons(&self) -> PathBuf {
        self.root.join("custom-icons")
    }
    pub fn icons(&self) -> PathBuf {
        self.local.join("icons")
    }
    pub fn logs(&self) -> PathBuf {
        self.local.join("logs")
    }
    pub fn skins(&self) -> PathBuf {
        self.root.join("skins")
    }
    pub fn backups(&self) -> PathBuf {
        self.root.join("backups")
    }
    pub fn desktop_lock(&self) -> PathBuf {
        self.local.join("desktop-icons.lock")
    }
    pub fn skin_dir(&self, id: &str) -> PathBuf {
        self.skins().join(id)
    }
}
