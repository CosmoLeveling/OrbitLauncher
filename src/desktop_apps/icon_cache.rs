use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static ICON_CACHE: OnceLock<HashMap<String, PathBuf>> = OnceLock::new();

const CACHE_FILE: &str = "/tmp/orbit_launcher_icon_cache.json";

pub fn build_icon_cache(_icon_size: u16) -> &'static HashMap<String, PathBuf> {
    ICON_CACHE.get_or_init(|| {
        if let Ok(data) = std::fs::read_to_string(CACHE_FILE) {
            if let Ok(map) = serde_json::from_str(&data) {
                eprintln!("  icon cache: loaded from disk");
                return map;
            }
        }

        let t = std::time::Instant::now();
        let mut map = HashMap::new();

        for dir in get_icon_dirs() {
            scan_dir(&dir, &mut map);
        }

        eprintln!(
            "  icon cache: built {} icons in {:?}",
            map.len(),
            t.elapsed()
        );

        if let Ok(json) = serde_json::to_string(&map) {
            let _ = std::fs::write(CACHE_FILE, json);
        }

        map
    })
}

fn get_icon_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();

    if let Ok(home) = std::env::var("HOME") {
        dirs.push(format!("{home}/.icons").into());
        dirs.push(format!("{home}/.local/share/icons").into());
    }

    dirs.push("/usr/share/icons".into());
    dirs.push("/usr/share/pixmaps".into());

    dirs
}

fn scan_dir(dir: &Path, map: &mut HashMap<String, PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };

    for entry in entries.flatten() {
        let path = entry.path();

        if path.is_dir() {
            scan_dir(&path, map);
            continue;
        }

        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };

        if !matches!(ext, "png" | "svg" | "xpm") {
            continue;
        }

        let Some(name) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };

        map.entry(name.to_string()).or_insert(path);
    }
}
