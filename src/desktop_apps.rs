use freedesktop_desktop_entry::{DesktopEntry, Iter, default_paths, get_languages_from_env};
use std::path::PathBuf;

mod icon_cache;
use icon_cache::build_icon_cache;

pub struct DesktopApp {
    pub name: String,
    pub exec_args: Vec<String>,
    pub icon_path: Option<PathBuf>,
}

struct PendingApp {
    name: String,
    exec_args: Vec<String>,
    icon_name: Option<String>,
}

pub fn scan_desktop_apps(icon_size: u16) -> Vec<DesktopApp> {
    let locales = get_languages_from_env();

    // -----------------------------
    // Parse desktop entries
    // -----------------------------
    let t_entries = std::time::Instant::now();
    let entries: Vec<DesktopEntry> = Iter::new(default_paths()).entries(Some(&locales)).collect();

    eprintln!(
        "  scan_desktop_apps: found+parsed {} .desktop entries in {:?}",
        entries.len(),
        t_entries.elapsed()
    );

    let t_filter = std::time::Instant::now();
    let mut pending = Vec::with_capacity(entries.len());

    for e in entries {
        if e.no_display() || e.hidden() || e.type_() != Some("Application") {
            continue;
        }

        if let Some(name) = e.name(&locales) {
            pending.push(PendingApp {
                name: name.into_owned(),
                icon_name: e.icon().map(str::to_owned),
                exec_args: e.parse_exec().unwrap_or_default(),
            });
        }
    }

    eprintln!(
        "  scan_desktop_apps: filtered to {} apps in {:?}",
        pending.len(),
        t_filter.elapsed()
    );

    let t_icons = std::time::Instant::now();

    let icon_cache = build_icon_cache(icon_size);

    eprintln!(
        "  scan_desktop_apps: using icon cache ({} icons) in {:?}",
        icon_cache.len(),
        t_icons.elapsed()
    );

    let mut apps = Vec::with_capacity(pending.len());

    for p in pending {
        let icon_path = p
            .icon_name
            .as_deref()
            .and_then(|name| icon_cache.get(name))
            .cloned();

        apps.push(DesktopApp {
            name: p.name,
            exec_args: p.exec_args,
            icon_path,
        });
    }

    apps.sort_by(|a, b| a.name.cmp(&b.name));
    apps
}
