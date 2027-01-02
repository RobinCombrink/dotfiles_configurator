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

struct ThrowawayKey {
    path: String,
    key: Key,
}

impl ThrowawayKey {
    fn of(test: &str) -> Self {
        let path = format!(
            r"Software\dotfiles_configurator-test-{}-{test}",
            std::process::id()
        );
        let key = CURRENT_USER.create(&path).unwrap();
        Self { path, key }
    }

    fn storing_search_path(test: &str, kind: Type, text: &str) -> Self {
        let throwaway = Self::of(test);
        let mut value = Value::from(text);
        value.set_ty(kind);
        throwaway.key.set_value(SEARCH_PATH_NAME, &value).unwrap();
        throwaway
    }

    fn search_path(&self) -> (Type, String) {
        let value = self.key.get_value(SEARCH_PATH_NAME).unwrap();
        (value.ty(), String::try_from(value).unwrap())
    }
}

impl Drop for ThrowawayKey {
    fn drop(&mut self) {
        CURRENT_USER.remove_tree(&self.path).unwrap();
    }
}

fn editor() -> VariableName {
    VariableName::try_from("EDITOR").unwrap()
}

fn read_back(test: &str, value: &str) -> Option<SetVariable> {
    let throwaway = ThrowawayKey::of(test);
    let name = editor();
    set_in(&throwaway.key, &name, &VariableValue::from(value)).unwrap();
    variable_in(&throwaway.key, &name).unwrap()
}

#[test]
fn a_variable_naming_another_is_read_back_as_one_windows_expands() {
    assert_eq!(
        read_back("naming-another", r"%USERPROFILE%\editor.exe"),
        Some(SetVariable::ToBeExpanded(VariableValue::from(
            r"%USERPROFILE%\editor.exe"
        )))
    );
}

#[test]
fn a_variable_naming_no_other_is_read_back_as_plain_text() {
    assert_eq!(
        read_back("naming-no-other", "nvim"),
        Some(SetVariable::AsPlainText(VariableValue::from("nvim")))
    );
}

#[test]
fn a_variable_the_key_does_not_hold_is_read_as_unset() {
    let throwaway = ThrowawayKey::of("unset");

    let read = variable_in(&throwaway.key, &editor()).unwrap();

    assert_eq!(read, None);
}

#[test]
fn a_variable_stored_as_a_number_is_refused_rather_than_read_as_unset() {
    let throwaway = ThrowawayKey::of("number");
    throwaway.key.set_u32("EDITOR", 7).unwrap();

    let read = variable_in(&throwaway.key, &editor());

    assert!(
        matches!(read, Err(RegistryReadFailure::ValueNotText { .. })),
        "{read:?}"
    );
}

#[test]
fn a_directory_put_on_a_search_path_keeps_the_entries_and_the_type_it_was_stored_with() {
    let carried =
        [("plain", Type::String), ("expanding", Type::ExpandString)].map(|(test, kind)| {
            let throwaway = ThrowawayKey::storing_search_path(test, kind, r"C:\first");
            carried_in(&throwaway.key, Path::new(r"C:\second")).unwrap();
            throwaway.search_path()
        });

    assert_eq!(
        carried,
        [Type::String, Type::ExpandString].map(|kind| (kind, r"C:\first;C:\second".to_owned()))
    );
}

#[test]
fn a_directory_put_on_a_search_path_never_stored_is_stored_as_text_windows_expands() {
    let throwaway = ThrowawayKey::of("never-stored");

    carried_in(&throwaway.key, Path::new(r"C:\tools")).unwrap();

    assert_eq!(
        throwaway.search_path(),
        (Type::ExpandString, r"C:\tools".to_owned())
    );
}

#[test]
fn a_directory_put_first_leads_the_search_path_and_keeps_the_type_it_was_stored_with() {
    let fronted = [
        ("fronted-plain", Type::String),
        ("fronted-expanding", Type::ExpandString),
    ]
    .map(|(test, kind)| {
        let throwaway = ThrowawayKey::storing_search_path(test, kind, r"C:\first");
        let fronted = fronted_in(&throwaway.key, Path::new(r"C:\second")).unwrap();
        (fronted, throwaway.search_path())
    });

    assert_eq!(
        fronted,
        [Type::String, Type::ExpandString]
            .map(|kind| (Fronted::Written, (kind, r"C:\second;C:\first".to_owned())))
    );
}

#[test]
fn a_directory_already_first_on_the_search_path_is_not_written_again() {
    let throwaway =
        ThrowawayKey::storing_search_path("already-first", Type::String, r"C:\first;C:\second");

    let fronted = fronted_in(&throwaway.key, Path::new(r"C:\first")).unwrap();

    assert_eq!(fronted, Fronted::AlreadyFirst);
}

#[test]
fn an_entry_naming_a_variable_is_read_as_stored_and_as_windows_expands_it() {
    let throwaway = ThrowawayKey::storing_search_path(
        "entry-expanded",
        Type::ExpandString,
        r"%SystemRoot%\tools",
    );

    let read = hive_search_path(&throwaway.key, RegistryKey::UserEnvironment).unwrap();

    let system_root = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
    assert_eq!(
        read,
        [
            PathBuf::from(r"%SystemRoot%\tools"),
            system_root.join("tools")
        ]
    );
}

#[test]
fn a_search_path_never_stored_is_read_as_holding_no_entry() {
    let throwaway = ThrowawayKey::of("read-never-stored");

    let read = hive_search_path(&throwaway.key, RegistryKey::UserEnvironment).unwrap();

    assert_eq!(read, Vec::<PathBuf>::new());
}
