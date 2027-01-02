use {
    super::*,
    crate::{BUILD_GENERATION, EstateDeclaration, Selector, WithinTheRepository},
    machine_manifest_document::{EstateName, Host, MachineClass},
    seeding::{Seeding, rand::RngExt},
    std::path::PathBuf,
};

fn a_selector(seeding: &mut Seeding) -> Selector {
    let classes = [None, Some(MachineClass::Personal), Some(MachineClass::Work)];
    let hosts = [None, Some(Host::Workstation), Some(Host::Cloud)];
    Selector {
        class: classes[seeding.random_range(0..classes.len())],
        host: hosts[seeding.random_range(0..hosts.len())],
    }
}

fn an_estate(seeding: &mut Seeding) -> EstateDeclaration {
    let name = seeding::a_file_name(seeding);
    let folder = PathBuf::from("estates").join(seeding::a_file_name(seeding));
    EstateDeclaration {
        name: seeding.accepted(EstateName::try_from(name.as_str())),
        folder: seeding.accepted(WithinTheRepository::try_from(folder)),
    }
}

fn configuration(seeding: &mut Seeding, slots_per_bank: Option<SlotsPerBank>) -> Configuration {
    Configuration {
        version: BUILD_GENERATION,
        applies_to: a_selector(seeding),
        estate: seeding.random_bool(0.5).then(|| an_estate(seeding)),
        slots_per_bank,
        workspaces: Vec::new(),
        resources: Vec::new(),
        notices: Vec::new(),
    }
}

fn named(position: usize) -> ConfigurationName {
    ConfigurationName::from(format!("{position}.dotconfig.json"))
}

fn resolved<const COUNT: usize>(
    seeding: &mut Seeding,
    declared: [Option<SlotsPerBank>; COUNT],
) -> Result<SlotsPerBank, SlotsPerBankUnsettled> {
    let configurations = declared.map(|slots_per_bank| configuration(seeding, slots_per_bank));
    let names: Vec<ConfigurationName> = (0..COUNT).map(named).collect();
    resolve_slots_per_bank(names.iter().zip(&configurations))
}

#[test]
fn a_set_declaring_no_slots_per_bank_is_refused() {
    let mut seeding = seeding::seeding!();

    assert_eq!(
        resolved(&mut seeding, [None, None]),
        Err(SlotsPerBankUnsettled::Undeclared)
    );
}

#[test]
fn the_one_configuration_declaring_slots_per_bank_decides_them() {
    let mut seeding = seeding::seeding!();

    for slots_per_bank in [SlotsPerBank::Two, SlotsPerBank::Three] {
        assert_eq!(
            resolved(&mut seeding, [None, Some(slots_per_bank)]),
            Ok(slots_per_bank)
        );
    }
}

#[test]
fn two_configurations_declaring_slots_per_bank_are_refused_naming_both() {
    let mut seeding = seeding::seeding!();

    assert_eq!(
        resolved(
            &mut seeding,
            [Some(SlotsPerBank::Two), None, Some(SlotsPerBank::Two)]
        ),
        Err(SlotsPerBankUnsettled::DeclaredTwice {
            first: named(0),
            second: named(2),
        })
    );
}
