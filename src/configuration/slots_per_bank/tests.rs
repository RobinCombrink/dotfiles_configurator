use {
    super::*,
    crate::configuration::{BUILD_GENERATION, GitHubAccount, Selector},
};

fn configuration(slots_per_bank: Option<SlotsPerBank>) -> Configuration {
    Configuration {
        version: BUILD_GENERATION,
        applies_to: Selector::default(),
        github_account: GitHubAccount::from("Alice"),
        estate: None,
        slots_per_bank,
        workspaces: Vec::new(),
        resources: Vec::new(),
        notices: Vec::new(),
    }
}

fn named(position: usize) -> ConfigurationName {
    ConfigurationName::from(format!("{position}.dotconfig.json"))
}

fn resolved(configurations: &[Configuration]) -> Result<SlotsPerBank, SlotsPerBankUnsettled> {
    let names: Vec<ConfigurationName> = (0..configurations.len()).map(named).collect();
    resolve_slots_per_bank(names.iter().zip(configurations))
}

#[test]
fn a_set_declaring_no_slots_per_bank_is_refused() {
    assert_eq!(
        resolved(&[configuration(None), configuration(None)]),
        Err(SlotsPerBankUnsettled::Undeclared)
    );
}

#[test]
fn the_one_configuration_declaring_slots_per_bank_decides_them() {
    for slots_per_bank in [SlotsPerBank::Two, SlotsPerBank::Three] {
        assert_eq!(
            resolved(&[configuration(None), configuration(Some(slots_per_bank))]),
            Ok(slots_per_bank)
        );
    }
}

#[test]
fn two_configurations_declaring_slots_per_bank_are_refused_naming_both() {
    assert_eq!(
        resolved(&[
            configuration(Some(SlotsPerBank::Two)),
            configuration(None),
            configuration(Some(SlotsPerBank::Two)),
        ]),
        Err(SlotsPerBankUnsettled::DeclaredTwice {
            first: named(0),
            second: named(2),
        })
    );
}
