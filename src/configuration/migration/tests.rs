use super::*;

fn migrated(written: &str) -> Selector {
    serde_json::from_str::<OutgoingAppliesTo>(written)
        .unwrap()
        .migrated()
}

#[test]
fn a_generation_13_configuration_for_everywhere_selects_every_machine() {
    assert!(migrated(r#""everywhere""#).selects_every_machine());
}

#[test]
fn a_generation_13_configuration_for_one_class_selects_that_class_on_any_host() {
    assert_eq!(
        migrated(r#""personal""#),
        Selector::of_class(MachineClass::Personal)
    );
    assert_eq!(
        migrated(r#""work""#),
        Selector::of_class(MachineClass::Work)
    );
}
