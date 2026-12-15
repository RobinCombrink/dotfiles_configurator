use std::io;
use std::process::ExitCode;

use git_reading::same_answers::Ended;

fn main() -> io::Result<ExitCode> {
    Ended::after(std::env::args_os().skip(1))
        .told(&mut io::stdout(), &mut io::stderr())
        .map(ExitCode::from)
}
