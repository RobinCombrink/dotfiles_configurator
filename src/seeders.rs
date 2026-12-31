pub(crate) fn selector_written(applies_to: &str) -> String {
    match applies_to {
        "everywhere" => "{}".to_owned(),
        class => format!(r#"{{ "class": "{class}" }}"#),
    }
}
