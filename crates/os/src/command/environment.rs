use super::*;
#[cfg(not(windows))]
use std::env;

#[cfg(not(windows))]
pub(super) fn build_sanitized_environment(
    requested_environment: BTreeMap<OsString, OsString>,
    trusted_search_directories: &[PathBuf],
) -> BTreeMap<OsString, OsString> {
    let mut environment = BTreeMap::new();

    environment.insert(
        OsString::from("PATH"),
        env::join_paths(trusted_search_directories).unwrap_or_default(),
    );

    environment.insert(OsString::from("LANG"), OsString::from("C.UTF-8"));
    environment.insert(OsString::from("LC_ALL"), OsString::from("C.UTF-8"));
    environment.insert(OsString::from("HOME"), OsString::from("/tmp/home"));
    environment.insert(OsString::from("TMPDIR"), OsString::from("/tmp"));

    for (name, value) in requested_environment {
        if is_safe_environment_name(&name) {
            environment.insert(name, value);
        }
    }

    environment
}

#[cfg(windows)]
pub(super) fn build_sanitized_environment(
    requested_environment: BTreeMap<OsString, OsString>,
    _trusted_search_directories: &[PathBuf],
) -> BTreeMap<OsString, OsString> {
    requested_environment
        .into_iter()
        .filter_map(|(name, value)| {
            let normalized_name = name.to_str()?.to_ascii_uppercase();
            is_safe_environment_name(OsStr::new(&normalized_name)).then(|| (OsString::from(normalized_name), value))
        })
        .collect()
}

pub(super) fn is_safe_environment_name(name: &OsStr) -> bool {
    matches!(
        name.to_str(),
        Some("LANG" | "LC_ALL" | "LC_CTYPE" | "RUSTUP_HOME" | "RUSTUP_TOOLCHAIN" | "TERM" | "TZ")
    )
}
