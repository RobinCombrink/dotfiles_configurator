use {
    crate::convergence::Impediment,
    configuration::{PackageCurrency, PackageVersion},
    std::fmt::Display,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VersionDrift<V> {
    NotInstalled,
    AtAnotherVersion { installed: V, declared: V },
    NewerOffered { installed: V, newer: V },
}

impl<V: PackageVersion> VersionDrift<V> {
    /// How a package has drifted from the currency declared for it, or `None` where it has not.
    /// What its manager offers is asked only for an installed package kept at the latest.
    ///
    /// ```
    /// # use {
    /// #     configuration::{CrateVersion, PackageCurrency},
    /// #     dotfiles_configurator::convergence::{VersionDrift, newer_of},
    /// # };
    /// let version = |stated| CrateVersion::try_from(stated).unwrap();
    /// let newest = version("15.1.0");
    ///
    /// let drift = VersionDrift::between(
    ///     &PackageCurrency::Latest,
    ///     Some(version("14.1.1")),
    ///     |installed| Ok(newer_of(installed, &newest)),
    /// );
    ///
    /// assert_eq!(
    ///     drift.unwrap(),
    ///     Some(VersionDrift::NewerOffered {
    ///         installed: version("14.1.1"),
    ///         newer: version("15.1.0"),
    ///     })
    /// );
    /// ```
    pub fn between(
        declared: &PackageCurrency<V>,
        installed: Option<V>,
        newer_offered: impl FnOnce(&V) -> Result<Option<V>, Impediment>,
    ) -> Result<Option<Self>, Impediment> {
        let Some(installed) = installed else {
            return Ok(Some(VersionDrift::NotInstalled));
        };

        match declared {
            PackageCurrency::Exactly(declared) if installed == *declared => Ok(None),
            PackageCurrency::Exactly(declared) => Ok(Some(VersionDrift::AtAnotherVersion {
                installed,
                declared: declared.clone(),
            })),
            PackageCurrency::Latest => Ok(newer_offered(&installed)?
                .map(|newer| VersionDrift::NewerOffered { installed, newer })),
        }
    }
}

pub fn newer_of<V: PackageVersion + Ord>(installed: &V, newest: &V) -> Option<V> {
    (newest > installed).then(|| newest.clone())
}

impl<V: PackageVersion> Display for VersionDrift<V> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VersionDrift::NotInstalled => write!(formatter, "{} has not installed it", V::MANAGER),
            VersionDrift::AtAnotherVersion {
                installed,
                declared,
            } => write!(
                formatter,
                "{installed} is installed, and the version declared is {declared}"
            ),
            VersionDrift::NewerOffered { installed, newer } => write!(
                formatter,
                "{installed} is installed, and {} offers {newer}",
                V::PUBLISHED_AT
            ),
        }
    }
}

#[cfg(test)]
mod tests;
