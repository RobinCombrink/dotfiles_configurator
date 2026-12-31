use std::io;

const ICON: &str = "assets/dotfiles_icon.ico";

fn main() -> io::Result<()> {
    println!("cargo::rerun-if-changed={ICON}");
    set_windows_icon()
}

#[cfg(target_family = "unix")]
fn set_windows_icon() -> io::Result<()> {
    Ok(())
}

#[cfg(target_family = "windows")]
fn set_windows_icon() -> io::Result<()> {
    use {std::env, winresource::WindowsResource};

    if env::var_os("CARGO_CFG_WINDOWS").is_some() {
        WindowsResource::new().set_icon(ICON).compile()?;
    }
    Ok(())
}
