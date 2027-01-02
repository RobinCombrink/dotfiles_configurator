use {
    crate::desired_state::ChangeSetResource,
    configuration::{Application, Package, Resource},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, strum::Display)]
#[strum(serialize_all = "lowercase")]
pub enum Lane {
    #[strum(to_string = "self")]
    Replacement,
    Repositories,
    Cargo,
    Install,
    Uv,
    Dotnet,
    Dart,
    Fvm,
    Instant,
    Commands,
}

impl Lane {
    pub fn of(resource: &ChangeSetResource) -> Self {
        let resource = match resource {
            ChangeSetResource::Declared(resource) => resource,
            ChangeSetResource::Member(_) => return Lane::Cargo,
            #[cfg(target_family = "windows")]
            ChangeSetResource::CargoBinariesFirst => return Lane::Instant,
        };
        if resource.replaces_the_running_build() {
            return Lane::Replacement;
        }

        match resource.declared() {
            Resource::Repository(_) => Lane::Repositories,
            Resource::Package(Package::Cargo(_)) => Lane::Cargo,
            Resource::Package(Package::Winget(_))
            | Resource::Application(Application::Installer(_)) => Lane::Install,
            Resource::Package(Package::UvTool(_)) => Lane::Uv,
            Resource::Package(Package::DotnetTool(_)) => Lane::Dotnet,
            Resource::Package(Package::Dart(_)) => Lane::Dart,
            Resource::Package(Package::Fvm(_)) => Lane::Fvm,
            Resource::Application(Application::ReleasedBinary(_))
            | Resource::EnvironmentVariable(_)
            | Resource::Symlink(_)
            | Resource::DirectoryLinks(_)
            | Resource::Registration(_) => Lane::Instant,
            Resource::Command(_) => Lane::Commands,
        }
    }
}

#[cfg(test)]
mod tests;
