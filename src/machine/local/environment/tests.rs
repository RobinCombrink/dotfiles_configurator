use super::*;

#[test]
fn only_a_value_the_registry_marks_for_expansion_is_read_as_one_windows_expands() {
    let tools = "%USERPROFILE%\\tools";

    assert_eq!(
        [Type::ExpandString, Type::String].map(|kind| set_as((kind, tools.to_owned()))),
        [
            SetVariable::ToBeExpanded(VariableValue::from(tools)),
            SetVariable::AsPlainText(VariableValue::from(tools)),
        ]
    );
}

#[test]
fn a_registry_failure_wrapping_an_os_error_is_read_as_that_os_error() {
    assert_eq!(os_error_within(0x8007_0005_u32.cast_signed()), 5);
}

#[test]
fn a_registry_failure_wrapping_no_os_error_is_kept_whole() {
    let unexpected = 0x8000_FFFF_u32.cast_signed();

    assert_eq!(os_error_within(unexpected), unexpected);
}
