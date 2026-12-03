#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Windows,
    Elsewhere,
}

impl Platform {
    pub fn this_machine() -> Self {
        if cfg!(windows) {
            return Platform::Windows;
        }
        Platform::Elsewhere
    }
}
