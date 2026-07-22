use freedesktop_desktop_entry::{DesktopEntry, Iter, default_paths, get_languages_from_env};
use freedesktop_icons::lookup;
use std::path::PathBuf;

pub struct DesktopApp {
    pub name: String,
    pub exec_args: Vec<String>,
    pub icon_path: Option<PathBuf>,
}

pub fn scan_desktop_apps(icon_size: u16) -> Vec<DesktopApp> {
    let locales = get_languages_from_env();

    let entries: Vec<DesktopEntry> = Iter::new(default_paths()).entries(Some(&locales)).collect();

    let mut apps: Vec<DesktopApp> = entries
        .into_iter()
        .filter(|e| !e.no_display() && !e.hidden() && e.type_() == Some("Application"))
        .filter_map(|e| {
            let name = e.name(&locales)?.to_string();

            let icon_path = e
                .icon()
                .and_then(|icon_name| lookup(icon_name).with_size(icon_size).find());
            let exec_args = e.parse_exec().unwrap_or_default();
            Some(DesktopApp {
                name,
                exec_args,
                icon_path,
            })
        })
        .collect();
    apps.sort_by(|a, b| a.name.cmp(&b.name));
    apps
}
