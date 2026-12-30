use {super::*, strum::VariantArray};

fn every_label() -> Vec<Labels> {
    MachineClass::VARIANTS
        .iter()
        .flat_map(|&class| {
            Host::VARIANTS
                .iter()
                .map(move |&host| Labels { class, host })
        })
        .collect()
}

fn read(written: &str) -> Result<Selector, serde_json::Error> {
    serde_json::from_str(written)
}

#[test]
fn a_selector_naming_no_axis_selects_every_machine() {
    let selector = read("{}").unwrap();

    assert!(selector.selects_every_machine());
    assert!(
        every_label()
            .into_iter()
            .all(|labels| selector.selects(labels))
    );
}

#[test]
fn an_omitted_axis_matches_a_machine_of_any_value_on_it() {
    let selector = read(r#"{ "class": "work" }"#).unwrap();

    for &host in Host::VARIANTS {
        assert!(selector.selects(Labels {
            class: MachineClass::Work,
            host
        }));
        assert!(!selector.selects(Labels {
            class: MachineClass::Personal,
            host
        }));
    }
}

#[test]
fn a_selector_naming_both_axes_selects_only_a_machine_matching_both() {
    let selector = read(r#"{ "class": "personal", "host": "cloud" }"#).unwrap();

    let selected: Vec<Labels> = every_label()
        .into_iter()
        .filter(|labels| selector.selects(*labels))
        .collect();

    assert_eq!(
        selected,
        vec![Labels {
            class: MachineClass::Personal,
            host: Host::Cloud
        }]
    );
}

#[test]
fn an_axis_written_as_null_is_refused() {
    assert!(read(r#"{ "class": null }"#).is_err());
    assert!(read(r#"{ "host": null }"#).is_err());
}

#[test]
fn a_misspelt_axis_is_refused_rather_than_matching_every_machine() {
    let refusal = read(r#"{ "clas": "work" }"#).unwrap_err();

    assert!(refusal.to_string().contains("clas"), "{refusal}");
}

#[test]
fn a_selector_is_written_naming_only_the_axes_it_selects_by() {
    for written in [
        "{}",
        r#"{"class":"work"}"#,
        r#"{"host":"cloud"}"#,
        r#"{"class":"personal","host":"workstation"}"#,
    ] {
        assert_eq!(
            serde_json::to_string(&read(written).unwrap()).unwrap(),
            written
        );
    }
}
