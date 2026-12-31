use super::*;

fn line_running(shell: Shell, arguments: &[&str]) -> CommandLine {
    let arguments: Vec<String> = arguments
        .iter()
        .map(|argument| (*argument).to_owned())
        .collect();
    CommandLine::from(ShellCommand {
        shell,
        arguments: &arguments,
    })
}

#[test]
fn a_declared_command_reaches_its_shell_as_one_string_so_the_shell_does_the_quoting() {
    let line = line_running(Shell::CommandPrompt, &["echo", "hello world"]);

    assert_eq!(line.program, "cmd");
    assert_eq!(line.arguments, ["/S", "/C", "\"echo hello world\""]);
}

#[test]
fn a_wsl_command_reaches_bash_without_a_login_shell_reading_it_first() {
    let line = line_running(Shell::Wsl, &["echo", "$HOME"]);

    assert_eq!(line.program, "wsl");
    assert_eq!(line.arguments, ["--exec", "bash", "-c", "echo $HOME"]);
}

#[test]
fn a_power_shell_command_runs_without_reading_the_persons_profile() {
    let line = line_running(Shell::PowerShell, &["Get-Date"]);

    assert_eq!(line.program, "pwsh");
    assert_eq!(line.arguments, ["-NoProfile", "-Command", "Get-Date"]);
}

#[test]
fn a_bash_command_is_run_through_bash() {
    let line = line_running(Shell::Bash, &["ls"]);

    assert_eq!(line.program, "bash");
    assert_eq!(line.arguments, ["-c", "ls"]);
}
