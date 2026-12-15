use std::path::Path;
use std::process::ExitCode;

use git_reading::same_answers::compared;

const DIFFERED: u8 = 1;
const NOT_COMPARED: u8 = 2;

fn main() -> ExitCode {
    let mut arguments = std::env::args_os().skip(1);
    let (Some(repository), None) = (arguments.next(), arguments.next()) else {
        eprintln!("usage: same-answers <repository>");
        return ExitCode::from(NOT_COMPARED);
    };
    match compared(Path::new(&repository)) {
        Ok(comparison) => {
            print!("{comparison}");
            if comparison.agreed() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(DIFFERED)
            }
        }
        Err(error) => {
            eprintln!("nothing was compared: {error}");
            ExitCode::from(NOT_COMPARED)
        }
    }
}
