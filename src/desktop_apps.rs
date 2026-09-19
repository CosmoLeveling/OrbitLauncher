use freedesktop_desktop_entry::{DesktopEntry, Iter, default_paths, get_languages_from_env};
use std::path::PathBuf;

mod icon_cache;
use icon_cache::build_icon_cache;

pub struct DesktopApp {
    pub name: String,
    pub desktop_id: String,
    pub exec_args: Vec<String>,
    pub icon_path: Option<PathBuf>,
}

struct PendingApp {
    name: String,
    desktop_id: String,
    exec_args: Vec<String>,
    icon_name: Option<String>,
}

pub fn scan_desktop_apps(icon_size: u16) -> Vec<DesktopApp> {
    let locales = get_languages_from_env();

    // ------------------------------------------------------------
    // Parse desktop entries
    // ------------------------------------------------------------

    let t_entries = std::time::Instant::now();

    let entries: Vec<DesktopEntry> = Iter::new(default_paths()).entries(Some(&locales)).collect();

    eprintln!(
        "  scan_desktop_apps: found+parsed {} .desktop entries in {:?}",
        entries.len(),
        t_entries.elapsed()
    );

    // ------------------------------------------------------------
    // Filter desktop entries
    // ------------------------------------------------------------

    let t_filter = std::time::Instant::now();

    let mut pending = Vec::with_capacity(entries.len());

    for entry in entries {
        if entry.no_display() || entry.hidden() || entry.type_() != Some("Application") {
            continue;
        }

        let Some(name) = entry.name(&locales) else {
            continue;
        };

        // DesktopEntry::id() returns a String directly.
        let desktop_id = entry.id().to_owned();

        pending.push(PendingApp {
            name: name.into_owned(),
            desktop_id,
            exec_args: entry.parse_exec().unwrap_or_default(),
            icon_name: entry.icon().map(str::to_owned),
        });
    }

    eprintln!(
        "  scan_desktop_apps: filtered to {} apps in {:?}",
        pending.len(),
        t_filter.elapsed()
    );

    // ------------------------------------------------------------
    // Build icon cache
    // ------------------------------------------------------------

    let t_icons = std::time::Instant::now();

    let icon_cache = build_icon_cache(icon_size);

    eprintln!(
        "  scan_desktop_apps: using icon cache ({} icons) in {:?}",
        icon_cache.len(),
        t_icons.elapsed()
    );

    // ------------------------------------------------------------
    // Build final application list
    // ------------------------------------------------------------

    let mut apps = Vec::with_capacity(pending.len());

    for app in pending {
        let icon_path = app
            .icon_name
            .as_deref()
            .and_then(|name| icon_cache.get(name))
            .cloned();

        apps.push(DesktopApp {
            name: app.name,
            desktop_id: app.desktop_id,
            exec_args: app.exec_args,
            icon_path,
        });
    }

    // Keep launcher sorted alphabetically.
    apps.sort_by(|a, b| a.name.cmp(&b.name));

    apps
}
