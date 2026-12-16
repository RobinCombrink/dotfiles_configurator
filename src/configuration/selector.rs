use {
    machine_manifest_document::{Host, Labels, MachineClass},
    schemars::JsonSchema,
    serde::{Deserialize, Deserializer, Serialize},
    std::fmt::Display,
};

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Hash)]
#[serde(deny_unknown_fields)]
#[schemars(
    description = "Which machines a configuration is for, by their labels. An omitted axis \
                   matches any machine, so {} selects every machine; the axes named must all \
                   match."
)]
pub struct Selector {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "named"
    )]
    #[schemars(with = "MachineClass", description = "The class of machine selected.")]
    pub class: Option<MachineClass>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "named"
    )]
    #[schemars(with = "Host", description = "The host the selected machines run on.")]
    pub host: Option<Host>,
}

fn named<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

impl Selector {
    /// ```
    /// use dotfiles_configurator::configuration::{Host, Labels, MachineClass, Selector};
    ///
    /// let personal_cloud = Labels { class: MachineClass::Personal, host: Host::Cloud };
    ///
    /// assert!(Selector::default().selects(personal_cloud));
    /// assert!(Selector::of_class(MachineClass::Personal).selects(personal_cloud));
    /// assert!(!Selector { class: None, host: Some(Host::Workstation) }.selects(personal_cloud));
    /// ```
    pub fn selects(&self, labels: Labels) -> bool {
        self.class.is_none_or(|class| class == labels.class)
            && self.host.is_none_or(|host| host == labels.host)
    }

    pub fn selects_every_machine(&self) -> bool {
        *self == Self::default()
    }

    pub fn of_class(class: MachineClass) -> Self {
        Self {
            class: Some(class),
            host: None,
        }
    }

    /// ```
    /// use dotfiles_configurator::configuration::{MachineClass, Selector};
    ///
    /// assert_eq!(Selector::default().repositories_leaf(), "Personal");
    /// assert_eq!(Selector::of_class(MachineClass::Work).repositories_leaf(), "Work");
    /// assert_eq!(Selector::of_class(MachineClass::Personal).repositories_leaf(), "Personal");
    /// ```
    pub fn repositories_leaf(self) -> &'static str {
        match self.class {
            Some(MachineClass::Work) => "Work",
            Some(MachineClass::Personal) | None => "Personal",
        }
    }
}

impl Display for Selector {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match (self.class, self.host) {
            (None, None) => formatter.write_str("every machine"),
            (Some(class), None) => write!(formatter, "machines of class {class}"),
            (None, Some(host)) => write!(formatter, "machines on a {host} host"),
            (Some(class), Some(host)) => {
                write!(formatter, "machines of class {class} on a {host} host")
            }
        }
    }
}

#[cfg(test)]
#[path = "selector/tests.rs"]
mod tests;
