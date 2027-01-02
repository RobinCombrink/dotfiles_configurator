use {
    crate::{
        names::{
            ApplicationName, BinaryName, DartPackageName, DotnetToolId, McpServerName, PackageName,
            UvToolName, VariableName, WingetPackageId,
        },
        path_folding,
        resource::{
            Application, ClaudeMcpServer, EnvironmentVariable, GitHubRepository, Package,
            Registration, RepositoryClone, Resource, SearchPathDirectory, SearchPathEntry, Symlink,
            Variable,
        },
    },
    std::{
        fmt::Display,
        path::{Path, PathBuf},
    },
};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct LinkPath(String);

impl LinkPath {
    pub fn under_home(home_directory: &Path, declared: &Path) -> Self {
        LinkPath(path_folding::comparable(&path_folding::home_relative_path(
            home_directory,
            declared,
        )))
    }
}

impl Display for LinkPath {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Identity {
    ClonedRepository(PathBuf),
    Application(ApplicationName),
    InstalledBinary(BinaryName),
    WingetPackage(WingetPackageId),
    CargoCrate(PackageName),
    UvTool(UvToolName),
    DartPackage(DartPackageName),
    DotnetTool(DotnetToolId),
    FlutterSdk,
    EnvironmentVariable(VariableName),
    SearchPathEntry(SearchPathDirectory),
    Symlink(LinkPath),
    ClaudeMcpServer(McpServerName),
    MachineManifest,
    #[cfg(target_family = "windows")]
    CargoBinariesFirst,
}

impl Display for Identity {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Identity::ClonedRepository(directory) => {
                write!(formatter, "the clone directory {}", directory.display())
            }
            Identity::Application(name) => write!(formatter, "the application {name}"),
            Identity::InstalledBinary(name) => {
                write!(formatter, "the binary {name} in the tool directory")
            }
            Identity::WingetPackage(id) => write!(formatter, "the winget package {id}"),
            Identity::CargoCrate(name) => write!(formatter, "the cargo crate {name}"),
            Identity::UvTool(name) => write!(formatter, "the uv tool {name}"),
            Identity::DartPackage(name) => write!(formatter, "the dart package {name}"),
            Identity::DotnetTool(id) => write!(formatter, "the dotnet tool {id}"),
            Identity::FlutterSdk => formatter.write_str("the machine's Flutter SDK"),
            Identity::EnvironmentVariable(name) => {
                write!(formatter, "the environment variable {name}")
            }
            Identity::SearchPathEntry(directory) => {
                write!(formatter, "the search path entry {directory}")
            }
            Identity::Symlink(link_path) => write!(formatter, "the link at {link_path}"),
            Identity::ClaudeMcpServer(name) => {
                write!(formatter, "the claude mcp server {name}")
            }
            Identity::MachineManifest => formatter.write_str("the machine manifest"),
            #[cfg(target_family = "windows")]
            Identity::CargoBinariesFirst => {
                formatter.write_str("the first entry of the Machine PATH")
            }
        }
    }
}

impl Resource {
    pub fn identity_within(
        &self,
        clone_directory_of: impl Fn(&GitHubRepository) -> Option<std::path::PathBuf>,
        home_directory: &Path,
    ) -> Option<Identity> {
        match self {
            Resource::Repository(RepositoryClone { repository, .. }) => {
                clone_directory_of(repository).map(Identity::ClonedRepository)
            }
            Resource::Application(Application::Installer(installer)) => {
                Some(Identity::Application(installer.name.clone()))
            }
            Resource::Application(Application::ReleasedBinary(binary)) => {
                Some(Identity::InstalledBinary(binary.installed_name()))
            }
            Resource::Package(Package::Winget(package)) => {
                Some(Identity::WingetPackage(package.id.clone()))
            }
            Resource::Package(Package::Cargo(package)) => {
                Some(Identity::CargoCrate(package.crate_name.clone()))
            }
            Resource::Package(Package::UvTool(package)) => {
                Some(Identity::UvTool(package.name.clone()))
            }
            Resource::Package(Package::Dart(package)) => {
                Some(Identity::DartPackage(package.name.clone()))
            }
            Resource::Package(Package::DotnetTool(package)) => {
                Some(Identity::DotnetTool(package.id.clone()))
            }
            Resource::Package(Package::Fvm(_)) => Some(Identity::FlutterSdk),
            Resource::EnvironmentVariable(EnvironmentVariable::Variable(Variable {
                name, ..
            })) => Some(Identity::EnvironmentVariable(name.clone())),
            Resource::EnvironmentVariable(EnvironmentVariable::SearchPathEntry(
                SearchPathEntry { directory },
            )) => Some(Identity::SearchPathEntry(directory.clone())),
            Resource::Symlink(Symlink { link_path, .. }) => Some(Identity::Symlink(
                LinkPath::under_home(home_directory, link_path),
            )),
            Resource::Registration(Registration::ClaudeMcpServer(ClaudeMcpServer {
                name, ..
            })) => Some(Identity::ClaudeMcpServer(name.clone())),
            Resource::Registration(Registration::MachineManifest(_)) => {
                Some(Identity::MachineManifest)
            }
            // ADR 0063
            Resource::DirectoryLinks(_) | Resource::Command(_) => None,
        }
    }
}

#[cfg(test)]
#[path = "identity/tests.rs"]
mod tests;
