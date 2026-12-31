use {
    configuration::{CrateVersion, PackageName},
    reqwest::StatusCode,
    serde::Deserialize,
    std::sync::Arc,
};

pub const SPARSE_INDEX: &str = "https://index.crates.io";

#[derive(Debug, Clone, thiserror::Error)]
pub enum CrateIndexReadFailure {
    #[error("Could not ask crates.io for {crate_name}: {error}")]
    Unasked {
        crate_name: PackageName,
        #[source]
        error: Arc<reqwest::Error>,
    },
    #[error("crates.io holds no crate named {crate_name}")]
    NoCrateNamed { crate_name: PackageName },
    #[error("crates.io refused to list {crate_name}: {status}")]
    Refused {
        crate_name: PackageName,
        status: StatusCode,
    },
    #[error("Could not read what crates.io lists for {crate_name}: {error}")]
    ListingUnread {
        crate_name: PackageName,
        #[source]
        error: Arc<reqwest::Error>,
    },
    #[error("the crates.io index entry for {crate_name} could not be read: {error}")]
    EntryUnparsed {
        crate_name: PackageName,
        #[source]
        error: Arc<serde_json::Error>,
    },
    #[error(
        "the crates.io index lists {crate_name} at {listed:?}, which is not a version: {error}"
    )]
    ListsAnUnreadableVersion {
        crate_name: PackageName,
        listed: String,
        #[source]
        error: Arc<semver::Error>,
    },
    #[error("crates.io lists no release of {crate_name} that is neither yanked nor a pre-release")]
    NoRelease { crate_name: PackageName },
}

/// The file of the crates.io sparse index that lists every published version of a crate.
///
/// ```
/// # use {configuration::PackageName, dotfiles_configurator::machine::crate_index_reading::index_file_of};
/// assert_eq!(index_file_of(&PackageName::try_from("a").expect("a package name")), "1/a");
/// assert_eq!(index_file_of(&PackageName::try_from("jq").expect("a package name")), "2/jq");
/// assert_eq!(index_file_of(&PackageName::try_from("Cfg").expect("a package name")), "3/c/cfg");
/// assert_eq!(index_file_of(&PackageName::try_from("ripgrep").expect("a package name")), "ri/pg/ripgrep");
/// ```
pub fn index_file_of(crate_name: &PackageName) -> String {
    let name = crate_name.as_ref().to_ascii_lowercase();

    match name.len() {
        1 => format!("1/{name}"),
        2 => format!("2/{name}"),
        3 => format!("3/{}/{name}", &name[..1]),
        _ => format!("{}/{}/{name}", &name[..2], &name[2..4]),
    }
}

// 2026-10-06: a crate crates.io does not hold answered 404.
pub fn listing_answered_with(
    crate_name: &PackageName,
    status: StatusCode,
) -> Result<(), CrateIndexReadFailure> {
    if status == StatusCode::NOT_FOUND {
        return Err(CrateIndexReadFailure::NoCrateNamed {
            crate_name: crate_name.clone(),
        });
    }
    if !status.is_success() {
        return Err(CrateIndexReadFailure::Refused {
            crate_name: crate_name.clone(),
            status,
        });
    }
    Ok(())
}

#[derive(Deserialize)]
struct ListedVersion {
    vers: String,
    yanked: bool,
}

// 2026-10-06: `https://index.crates.io/ri/pg/ripgrep` held one JSON object per line, one per
// published version, carrying the version as `vers` and a boolean `yanked`.
pub fn newest_listed(
    crate_name: &PackageName,
    index_file: &str,
) -> Result<CrateVersion, CrateIndexReadFailure> {
    let mut newest: Option<semver::Version> = None;
    for line in index_file.lines().filter(|line| !line.trim().is_empty()) {
        let listed: ListedVersion =
            serde_json::from_str(line).map_err(|error| CrateIndexReadFailure::EntryUnparsed {
                crate_name: crate_name.clone(),
                error: Arc::new(error),
            })?;
        let version = match semver::Version::parse(&listed.vers) {
            Ok(version) => version,
            Err(error) => {
                return Err(CrateIndexReadFailure::ListsAnUnreadableVersion {
                    crate_name: crate_name.clone(),
                    listed: listed.vers,
                    error: Arc::new(error),
                });
            }
        };
        if listed.yanked || !version.pre.is_empty() {
            continue;
        }
        if newest.as_ref().is_none_or(|held| version > *held) {
            newest = Some(version);
        }
    }

    newest
        .map(CrateVersion::from)
        .ok_or_else(|| CrateIndexReadFailure::NoRelease {
            crate_name: crate_name.clone(),
        })
}

#[cfg(test)]
mod tests;
