use {
    crate::machine::{
        DartBundleInUse, PrivilegeRefusal, UnmovedProgram, UnmovedPrograms, UvObstacle,
        WingetObstacle,
    },
    std::convert::Infallible,
};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HeldReason {
    #[error("elevation declined; apply again and allow the elevation prompt")]
    ElevationDeclined,
    #[error(transparent)]
    Winget(#[from] WingetObstacle),
    #[error(transparent)]
    Uv(#[from] UvObstacle),
    #[error(transparent)]
    Dart(#[from] DartBundleInUse),
    #[error("{0}")]
    NotMovedAside(UnmovedPrograms),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Obstacle {
    Held(HeldReason),
    Refused(PrivilegeRefusal),
}

impl From<PrivilegeRefusal> for Obstacle {
    fn from(refusal: PrivilegeRefusal) -> Self {
        Obstacle::Refused(refusal)
    }
}

impl From<WingetObstacle> for Obstacle {
    fn from(obstacle: WingetObstacle) -> Self {
        Obstacle::Held(HeldReason::from(obstacle))
    }
}

impl From<UvObstacle> for Obstacle {
    fn from(obstacle: UvObstacle) -> Self {
        Obstacle::Held(HeldReason::from(obstacle))
    }
}

impl From<DartBundleInUse> for Obstacle {
    fn from(obstacle: DartBundleInUse) -> Self {
        Obstacle::Held(HeldReason::from(obstacle))
    }
}

impl From<UnmovedPrograms> for Obstacle {
    fn from(programs: UnmovedPrograms) -> Self {
        Obstacle::Held(HeldReason::NotMovedAside(programs))
    }
}

impl From<UnmovedProgram> for Obstacle {
    fn from(program: UnmovedProgram) -> Self {
        Obstacle::from(UnmovedPrograms::from(program))
    }
}

impl From<Infallible> for Obstacle {
    fn from(never: Infallible) -> Self {
        match never {}
    }
}

#[cfg(test)]
mod tests;
