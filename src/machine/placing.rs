use {
    crate::{
        configuration::Tool,
        machine::{
            CommandOutput, DisplacingInvocation, HeldReason, Placement, RefusedCopy,
            UnmovedProgram, WriteInvocation,
        },
    },
    anyhow::{Result, anyhow},
    std::path::{Path, PathBuf},
};

// ADR 0022
pub trait RunningImages {
    fn displace(&self, destination: &Path) -> Result<PathBuf, UnmovedProgram>;

    fn restore(&self, superseded: &Path, destination: &Path) -> Result<()>;
}

impl WriteInvocation {
    pub fn placement(
        &self,
        output: &CommandOutput,
        already_holds_the_copy: impl FnOnce(&RefusedCopy) -> Result<bool>,
    ) -> Result<Placement<HeldReason>> {
        if output.exited.succeeded() {
            return Ok(Placement::Placed);
        }
        if let Some(reason) = self.held_by(output) {
            return Ok(Placement::Stopped(reason));
        }

        let Some(copy) = self.refused_copy(output) else {
            return Err(refused(self.tool(), &self.arguments(), output));
        };
        match already_holds_the_copy(&copy)? {
            true => Ok(Placement::Placed),
            false => Ok(Placement::Stopped(HeldReason::BeingExecuted(
                copy.destination,
            ))),
        }
    }
}

impl DisplacingInvocation {
    // ADR 0022
    // 2026-12-30: with two programs of one crate running, `cargo install --force` names only the
    // first it could not replace and exits 101. Programs it had replaced by then stay replaced, and
    // those it had put at a free name are removed again. cargo 1.99.1 on Windows 11.
    pub async fn placement_over(
        &self,
        images: &impl RunningImages,
        mut attempt: impl AsyncFnMut() -> Result<CommandOutput>,
    ) -> Result<Placement<UnmovedProgram>> {
        let mut displaced = Displaced::default();
        loop {
            let output = match attempt().await {
                Ok(output) => output,
                Err(failure) => return Err(displaced.restoring(images, failure)),
            };
            if output.exited.succeeded() {
                return Ok(Placement::Placed);
            }

            let Some(destination) = self.refused_destination(&output) else {
                let failure = refused(self.tool(), &self.arguments(), &output);
                return Err(displaced.restoring(images, failure));
            };
            let superseded = match images.displace(&destination) {
                Ok(superseded) => superseded,
                Err(unmoved) => {
                    displaced.restored(images)?;
                    return Ok(Placement::Stopped(unmoved));
                }
            };
            displaced.0.push(DisplacedImage {
                destination,
                superseded,
            });
        }
    }
}

#[derive(Debug, Default)]
struct Displaced(Vec<DisplacedImage>);

#[derive(Debug)]
struct DisplacedImage {
    destination: PathBuf,
    superseded: PathBuf,
}

impl Displaced {
    fn restored(self, images: &impl RunningImages) -> Result<()> {
        let restored: Vec<Result<()>> = self
            .0
            .iter()
            .map(|image| images.restore(&image.superseded, &image.destination))
            .collect();
        restored.into_iter().collect()
    }

    fn restoring(self, images: &impl RunningImages, failure: anyhow::Error) -> anyhow::Error {
        self.0.iter().fold(failure, |failure, image| {
            failure_after(
                images.restore(&image.superseded, &image.destination),
                failure,
            )
        })
    }
}

pub(super) fn failure_after(restored: Result<()>, failure: anyhow::Error) -> anyhow::Error {
    match restored {
        Ok(()) => failure,
        Err(unrestored) => failure.context(format!("{unrestored:#}")),
    }
}

pub(super) fn refused(tool: Tool, arguments: &[String], output: &CommandOutput) -> anyhow::Error {
    anyhow!(
        "{tool} {} failed, {}:\n{}\n{}",
        arguments.join(" "),
        output.exited,
        output.standard_output.trim(),
        output.standard_error.trim()
    )
}

#[cfg(test)]
mod tests;
