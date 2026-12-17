use {
    crate::configuration::{Configuration, names::ConfigurationName},
    machine_manifest_document::SlotsPerBank,
    std::fmt::Display,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlotsPerBankUnsettled {
    Undeclared,
    DeclaredTwice {
        first: ConfigurationName,
        second: ConfigurationName,
    },
}

impl Display for SlotsPerBankUnsettled {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Undeclared => formatter.write_str(
                "No configuration applying to this machine declares how many slots a bank \
                 holds. A machine's slots per bank are declared by exactly one configuration.",
            ),
            Self::DeclaredTwice { first, second } => write!(
                formatter,
                "How many slots a bank holds is declared by both {first} and {second}. A \
                 machine's slots per bank are declared by exactly one configuration."
            ),
        }
    }
}

impl std::error::Error for SlotsPerBankUnsettled {}

pub fn resolve_slots_per_bank<'configuration>(
    configurations: impl IntoIterator<
        Item = (
            &'configuration ConfigurationName,
            &'configuration Configuration,
        ),
    >,
) -> Result<SlotsPerBank, SlotsPerBankUnsettled> {
    let mut declared: Option<(&ConfigurationName, SlotsPerBank)> = None;

    for (name, configuration) in configurations {
        let Some(slots_per_bank) = configuration.slots_per_bank else {
            continue;
        };
        if let Some((first, _)) = declared {
            return Err(SlotsPerBankUnsettled::DeclaredTwice {
                first: first.clone(),
                second: name.clone(),
            });
        }
        declared = Some((name, slots_per_bank));
    }

    declared
        .map(|(_, slots_per_bank)| slots_per_bank)
        .ok_or(SlotsPerBankUnsettled::Undeclared)
}

#[cfg(test)]
#[path = "slots_per_bank/tests.rs"]
mod tests;
