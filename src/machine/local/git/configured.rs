use {
    gix::{
        bstr::{BString, ByteVec},
        config::{
            File, Source,
            file::{Metadata, includes, init},
            path::interpolate,
            source::Kind,
        },
        sec::Trust,
    },
    std::{
        env,
        path::{Path, PathBuf},
    },
};

const LINE_ENDINGS: [&str; 2] = ["core.autocrlf", "core.eol"];

#[derive(Debug, Clone)]
pub struct GitConfiguration {
    home: PathBuf,
    files: Vec<(Source, PathBuf)>,
}

impl GitConfiguration {
    pub fn of_this_machine(home: &Path) -> Self {
        let files = [Kind::GitInstallation, Kind::System, Kind::Global]
            .iter()
            .flat_map(|kind| kind.sources())
            .filter_map(|source| {
                let file = source.storage_location(&mut |name| env::var_os(name))?;
                Some((*source, file))
            })
            .collect();
        Self {
            home: home.to_path_buf(),
            files,
        }
    }

    pub fn kept_in(home: &Path, file: PathBuf) -> Self {
        Self {
            home: home.to_path_buf(),
            files: vec![(Source::User, file)],
        }
    }

    pub(super) fn line_endings(&self, git_directory: &Path) -> gix::Result<Vec<BString>> {
        let files = self
            .files
            .iter()
            .filter(|(_, file)| file.is_file())
            .map(|(source, file)| Metadata::from(*source).at(file).with(Trust::Full));
        let includes = includes::Options::follow(
            interpolate::Context {
                git_install_dir: None,
                home_dir: Some(&self.home),
                home_for_user: Some(interpolate::home_for_user),
            },
            includes::conditional::Context {
                git_dir: Some(git_directory),
                branch_name: None,
            },
        );
        let configuration = File::from_paths_metadata(
            files,
            init::Options {
                includes,
                ..init::Options::default()
            },
        )?
        .unwrap_or_default();

        Ok(LINE_ENDINGS
            .into_iter()
            .filter_map(|key| {
                let value = configuration.string_implicit(key)?;
                let mut setting = BString::from(format!("{key}="));
                setting.push_str(value.as_ref().map_or(b"true".as_slice(), |value| value));
                Some(setting)
            })
            .collect())
    }
}
