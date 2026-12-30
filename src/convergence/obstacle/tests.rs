use super::*;

#[test]
fn declined_elevation_names_applying_again_and_allowing_the_prompt_as_its_remedy() {
    let shown = HeldReason::ElevationDeclined.to_string();

    assert!(
        shown.contains("apply again") && shown.contains("allow the elevation prompt"),
        "{shown}"
    );
}
