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
