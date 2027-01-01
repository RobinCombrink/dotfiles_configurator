use std::collections::BTreeSet;

use serde::Deserialize;

use crate::Host;

/// The `[package.metadata]` of a workspace member, as far as dotfiles_configurator reads it. The
/// tables other programs keep there are theirs, and are passed over.
///
/// ```
/// use machine_manifest_document::{Host, MemberMetadata};
///
/// let metadata: MemberMetadata = serde_json::from_str(
///     r#"{ "dotfiles-configurator": { "hosts": ["workstation"] }, "docs.rs": {} }"#,
/// )
/// .expect("a table this program reads");
///
/// assert!(metadata.dotfiles_configurator.hosts.includes(Host::Workstation));
/// assert!(!metadata.dotfiles_configurator.hosts.includes(Host::Cloud));
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct MemberMetadata {
    #[serde(default, rename = "dotfiles-configurator")]
    pub dotfiles_configurator: ConfiguratorTable,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConfiguratorTable {
    #[serde(default)]
    pub hosts: MemberHosts,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(from = "ListedHosts")]
pub enum MemberHosts {
    #[default]
    Every,
    Only(ListedHosts),
}

impl MemberHosts {
    pub fn includes(&self, host: Host) -> bool {
        match self {
            MemberHosts::Every => true,
            MemberHosts::Only(ListedHosts(listed)) => listed.contains(&host),
        }
    }
}

impl From<ListedHosts> for MemberHosts {
    fn from(listed: ListedHosts) -> Self {
        MemberHosts::Only(listed)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "BTreeSet<Host>")]
pub struct ListedHosts(BTreeSet<Host>);

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("`hosts` lists no host; leave it out for a member of every host")]
pub struct NoHostListed;

impl TryFrom<BTreeSet<Host>> for ListedHosts {
    type Error = NoHostListed;

    fn try_from(listed: BTreeSet<Host>) -> Result<Self, Self::Error> {
        match listed.is_empty() {
            true => Err(NoHostListed),
            false => Ok(Self(listed)),
        }
    }
}

#[cfg(test)]
mod tests;
