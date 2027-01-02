use {
    super::*,
    configuration::{CrateVersion, DotnetToolVersion},
    proptest::prelude::*,
    std::cmp::Ordering,
};

fn version<V: PackageVersion>(stated: &str) -> V {
    V::try_from(stated)
        .ok()
        .expect("a version its manager writes")
}

fn drift_at_the_latest<V: PackageVersion + Ord>(
    installed: &V,
    newest: &V,
) -> Option<VersionDrift<V>> {
    VersionDrift::between(
        &PackageCurrency::Latest,
        Some(installed.clone()),
        |installed| Ok(newer_of(installed, newest)),
    )
    .expect("a newest version that was read")
}

fn drift_at_exactly<V: PackageVersion>(installed: &V, declared: &V) -> Option<VersionDrift<V>> {
    VersionDrift::between(
        &PackageCurrency::Exactly(declared.clone()),
        Some(installed.clone()),
        |_| panic!("the newest version was read for a package declared at exactly one"),
    )
    .expect("a drift that needs nothing read")
}

fn drift_expected_at_the_latest<V: PackageVersion + Ord>(
    installed: &V,
    newest: &V,
    order: Ordering,
) -> Option<VersionDrift<V>> {
    match order {
        Ordering::Less => Some(VersionDrift::NewerOffered {
            installed: installed.clone(),
            newer: newest.clone(),
        }),
        Ordering::Equal | Ordering::Greater => None,
    }
}

fn drift_expected_at_exactly<V: PackageVersion>(
    installed: &V,
    declared: &V,
    order: Ordering,
) -> Option<VersionDrift<V>> {
    match order {
        Ordering::Equal => None,
        Ordering::Less | Ordering::Greater => Some(VersionDrift::AtAnotherVersion {
            installed: installed.clone(),
            declared: declared.clone(),
        }),
    }
}

fn three_parts() -> impl Strategy<Value = [u32; 3]> {
    prop::array::uniform3(0..3_u32)
}

fn written([major, minor, patch]: [u32; 3]) -> String {
    format!("{major}.{minor}.{patch}")
}

proptest! {
    #[test]
    fn a_package_kept_at_the_latest_drifts_only_while_a_newer_version_is_published(
        installed in three_parts(),
        newest in three_parts(),
    ) {
        let order = installed.cmp(&newest);
        let (installed, newest) = (written(installed), written(newest));
        let [crate_installed, crate_newest] =
            [&installed, &newest].map(|stated| version::<CrateVersion>(stated));
        let [tool_installed, tool_newest] =
            [&installed, &newest].map(|stated| version::<DotnetToolVersion>(stated));

        prop_assert_eq!(
            drift_at_the_latest(&crate_installed, &crate_newest),
            drift_expected_at_the_latest(&crate_installed, &crate_newest, order)
        );
        prop_assert_eq!(
            drift_at_the_latest(&tool_installed, &tool_newest),
            drift_expected_at_the_latest(&tool_installed, &tool_newest, order)
        );
    }

    #[test]
    fn a_package_declared_at_exactly_one_version_drifts_at_every_other_without_reading_the_newest(
        installed in three_parts(),
        declared in three_parts(),
    ) {
        let order = installed.cmp(&declared);
        let (installed, declared) = (written(installed), written(declared));
        let [crate_installed, crate_declared] =
            [&installed, &declared].map(|stated| version::<CrateVersion>(stated));
        let [tool_installed, tool_declared] =
            [&installed, &declared].map(|stated| version::<DotnetToolVersion>(stated));

        prop_assert_eq!(
            drift_at_exactly(&crate_installed, &crate_declared),
            drift_expected_at_exactly(&crate_installed, &crate_declared, order)
        );
        prop_assert_eq!(
            drift_at_exactly(&tool_installed, &tool_declared),
            drift_expected_at_exactly(&tool_installed, &tool_declared, order)
        );
    }
}

#[test]
fn a_crate_one_step_behind_the_newest_published_drifts_and_one_a_step_ahead_does_not() {
    let [behind, newest, ahead] = ["15.0.9", "15.1.0", "15.1.1"].map(version::<CrateVersion>);

    assert_eq!(
        drift_at_the_latest(&behind, &newest),
        Some(VersionDrift::NewerOffered {
            installed: behind,
            newer: newest.clone(),
        })
    );
    assert_eq!(drift_at_the_latest(&newest, &newest), None);
    assert_eq!(drift_at_the_latest(&ahead, &newest), None);
}

#[test]
fn a_package_its_manager_does_not_hold_has_drifted_whatever_currency_is_declared() {
    for declared in [
        PackageCurrency::Latest,
        PackageCurrency::Exactly(version::<CrateVersion>("1.0.0")),
    ] {
        let drift = VersionDrift::between(&declared, None, |_| {
            panic!("the newest version was read for a package that is not installed")
        });

        assert_eq!(
            drift.expect("a drift that needs nothing read"),
            Some(VersionDrift::NotInstalled)
        );
    }
}
