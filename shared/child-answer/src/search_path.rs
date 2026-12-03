use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use platform::Platform;

const WINDOWS_DEFAULT_EXTENSIONS: [&str; 4] = [".COM", ".EXE", ".BAT", ".CMD"];

pub fn find_program(
    name: &str,
    search_path: &OsStr,
    extensions: &[OsString],
    is_file: &impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    std::env::split_paths(search_path)
        .find_map(|directory| program_in(&directory, name, extensions, is_file))
}

pub fn resolved_program(name: &str, platform: Platform) -> Option<PathBuf> {
    resolved_through(
        name,
        &std::env::var_os("PATH").unwrap_or_default(),
        std::env::var_os("PATHEXT"),
        platform,
        &Path::is_file,
    )
}

fn resolved_through(
    name: &str,
    search_path: &OsStr,
    path_extensions: Option<OsString>,
    platform: Platform,
    is_file: &impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    find_program(
        name,
        search_path,
        &executable_extensions(path_extensions, platform),
        is_file,
    )
}

pub fn program_in(
    directory: &Path,
    name: &str,
    extensions: &[OsString],
    is_file: &impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    extensions
        .iter()
        .map(|extension| {
            let mut file_name = OsString::from(name);
            file_name.push(extension);
            directory.join(file_name)
        })
        .find(|candidate| is_file(candidate))
}

/// ```
/// use std::ffi::OsString;
/// use child_answer::search_path::executable_extensions;
/// use platform::Platform;
///
/// let listed = || Some(OsString::from(".EXE;.BAT"));
///
/// assert_eq!(
///     executable_extensions(listed(), Platform::Windows),
///     [OsString::from(".EXE"), OsString::from(".BAT")]
/// );
/// assert_eq!(executable_extensions(listed(), Platform::Elsewhere), [OsString::new()]);
/// ```
pub fn executable_extensions(
    path_extensions: Option<OsString>,
    platform: Platform,
) -> Vec<OsString> {
    if platform == Platform::Elsewhere {
        return vec![OsString::new()];
    }
    match path_extensions {
        Some(listed) => listed
            .to_string_lossy()
            .split(';')
            .filter(|extension| !extension.is_empty())
            .map(OsString::from)
            .collect(),
        None => WINDOWS_DEFAULT_EXTENSIONS
            .iter()
            .map(OsString::from)
            .collect(),
    }
}

#[cfg(test)]
mod tests;
