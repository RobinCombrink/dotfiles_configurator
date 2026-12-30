Feature: Applying a change set

  Applying enacts a change set and keeps going until a pass changes nothing, because whether a
  resource can be converged is read from the machine rather than assumed from order.

  Scenario: Applying to a machine with no drift changes nothing
    Given Alice declares the application "Neovim"
    And Neovim is installed on Alice's machine
    When Alice applies
    Then nothing on Alice's machine has changed
    And the machine is reported as converged

  Scenario: A symlink waits for the dotfiles repository and converges once it is cloned
    Given Alice's configurations come from the dotfiles repository
    And Alice declares the symlink "gitconfig/.gitconfig" at ".gitconfig"
    And the dotfiles repository holds "gitconfig/.gitconfig"
    And the dotfiles repository has not been cloned on Alice's machine
    When Alice applies
    Then the dotfiles repository is cloned on Alice's machine
    And the link ".gitconfig" points into the dotfiles repository
    And the machine is reported as converged

  Scenario: A workspace whose repository is still not cloned at the last pass is carried into the outcome
    Given Alice declares the cargo workspace in the dotfiles repository
    And the workspace holds the crate "stop-gate"
    And the dotfiles repository has not been cloned on Alice's machine
    When Alice applies
    Then the outcome names the cargo workspace in the dotfiles repository as uncloned
    And the machine is not reported as converged

  Scenario: A workspace whose repository the run clones is not carried into the outcome as uncloned
    Given Alice's configurations come from the dotfiles repository
    And Alice declares the cargo workspace in the dotfiles repository
    And the workspace holds the crate "stop-gate"
    And the dotfiles repository has not been cloned on Alice's machine
    When Alice applies
    Then the outcome names no workspace as uncloned
    And the machine is reported as converged

  Scenario: A build behind its own latest release installs the newer one over itself
    Given a newer configurator than this machine holds has been released
    When Alice applies
    Then the configurator reports the version of its latest release
    And the rest of the run is handed to the newer configurator

  Scenario: Nothing after the configurator's own update is converged by the build it replaced
    Given a newer configurator than this machine holds has been released
    And Alice declares the application "Neovim"
    And Neovim is not installed on Alice's machine
    When Alice applies
    Then the rest of the run is handed to the newer configurator
    And Neovim is not yet installed on Alice's machine

  Scenario: A newer configurator that still reads as behind is not installed again in the same run
    Given a newer configurator than this machine holds has been released
    And Alice's run is being carried on by the build that replaced "3.18.0"
    When Alice applies
    Then the run reports a failure mentioning "3.18.0"
    And the configurator still reports the version the machine held

  Scenario: The build that took over a run converges the rest of it
    Given a newer configurator than this machine holds has been released
    And Alice's run is being carried on by the build that replaced "3.18.0"
    And Alice declares the application "Neovim"
    And Neovim is not installed on Alice's machine
    When Alice applies
    Then Neovim is installed on Alice's machine

  Scenario: A build that cannot replace its own running image is held rather than reported as updated
    Given a newer configurator than this machine holds has been released
    And Alice's machine is running the configurator and will not let it be replaced
    When Alice applies
    Then 1 resource is reported as held
    And the machine is not reported as converged

  Scenario: A released binary is installed under the name its archive entry carries
    Given Alice declares the released binary "rg.exe" from "BurntSushi/ripgrep"
    And the latest release of "BurntSushi/ripgrep" is "v15.1.0"
    When Alice applies
    Then "rg.exe" is installed in the tool directory
    And the machine is reported as converged

  Scenario: A binary whose version cannot be read is left alone rather than installed over
    Given Alice declares the released binary "rg.exe" from "BurntSushi/ripgrep"
    And the latest release of "BurntSushi/ripgrep" is "v15.1.0"
    And "rg.exe" is installed and reports "ripgrep version 15.1.0"
    When Alice applies
    Then "rg.exe" reports "ripgrep version 15.1.0"
    And 1 resource is reported as blocked
    And the machine is not reported as converged

  Scenario: A released binary behind the latest release is replaced by it
    Given Alice declares the released binary "rg.exe" from "BurntSushi/ripgrep"
    And the latest release of "BurntSushi/ripgrep" is "v15.1.0"
    And "rg.exe" is installed and reports "ripgrep 14.0.0"
    When Alice applies
    Then "rg.exe" reports "15.1.0"
    And the machine is reported as converged

  Scenario: A resource that fails to converge does not stop the ones declared after it
    Given Alice declares the application "Broken"
    And Alice declares the application "Discord"
    And Broken is not installed on Alice's machine
    And Discord is not installed on Alice's machine
    And installing Broken fails on Alice's machine
    When Alice applies
    Then Discord is installed on Alice's machine
    And 1 resource is reported as failed
    And the machine is not reported as converged

  Scenario: A uv tool uv does not hold is installed at the newest version that resolves
    Given Alice declares the uv tool "serena-agent"
    And the newest version of "serena-agent" that resolves is "1.7.0"
    When Alice applies
    Then uv holds "serena-agent" at "1.7.0" on Alice's machine
    And the machine is reported as converged

  Scenario: A uv tool behind the newest version that resolves is upgraded to it
    Given Alice declares the uv tool "serena-agent"
    And uv holds "serena-agent" at "1.5.3" on Alice's machine
    And the newest version of "serena-agent" that resolves is "1.7.0"
    When Alice applies
    Then uv holds "serena-agent" at "1.7.0" on Alice's machine
    And the machine is reported as converged

  Scenario: A uv tool pinned by an earlier declaration and now declaring no version reaches the newest version
    Given Alice declares the uv tool "serena-agent"
    And uv holds "serena-agent" pinned at "1.5.3" by an earlier declaration on Alice's machine
    And the newest version of "serena-agent" that resolves is "1.7.0"
    When Alice applies
    Then uv holds "serena-agent" at "1.7.0" on Alice's machine
    And the machine is reported as converged

  Scenario: A uv tool at another version than declared is moved to the declared one
    Given Alice declares the uv tool "serena-agent" at "1.5.3"
    And uv holds "serena-agent" at "1.7.0" on Alice's machine
    And the newest version of "serena-agent" that resolves is "1.7.0"
    When Alice applies
    Then uv holds "serena-agent" at "1.5.3" on Alice's machine
    And the machine is reported as converged

  Scenario: A .NET tool dotnet does not hold is installed at the newest version NuGet publishes
    Given Alice declares the .NET tool "csharp-ls"
    And NuGet publishes "csharp-ls" at "0.29.0" at the newest
    When Alice applies
    Then dotnet holds "csharp-ls" at "0.29.0" on Alice's machine
    And the machine is reported as converged

  Scenario: A .NET tool declaring no version behind the newest NuGet publishes is updated to it
    Given Alice declares the .NET tool "csharp-ls"
    And dotnet holds "csharp-ls" at "0.28.0" on Alice's machine
    And NuGet publishes "csharp-ls" at "0.29.0" at the newest
    When Alice applies
    Then dotnet holds "csharp-ls" at "0.29.0" on Alice's machine
    And the machine is reported as converged

  Scenario: A .NET tool installed at a newer version than declared is moved back to the declared one
    Given Alice declares the .NET tool "dotnet-stryker" at "5.0.0"
    And dotnet holds "dotnet-stryker" at "5.1.0" on Alice's machine
    When Alice applies
    Then dotnet holds "dotnet-stryker" at "5.0.0" on Alice's machine
    And the machine is reported as converged

  Scenario: A cargo package pinned to a version is installed at that version
    Given Alice declares the cargo package "cargo-mutants" at "27.1.0"
    When Alice applies
    Then cargo holds "cargo-mutants" at "27.1.0" on Alice's machine
    And the machine is reported as converged

  Scenario: A cargo package installed at another version than declared is reinstalled at the declared one
    Given Alice declares the cargo package "cargo-mutants" at "27.1.0"
    And cargo holds "cargo-mutants" at "27.0.0" on Alice's machine
    When Alice applies
    Then cargo holds "cargo-mutants" at "27.1.0" on Alice's machine
    And the machine is reported as converged

  Scenario: A cargo package declaring no version behind the newest crates.io publishes is upgraded to it
    Given Alice declares the cargo package "ripgrep"
    And cargo holds "ripgrep" at "14.1.1" on Alice's machine
    And crates.io publishes "ripgrep" at "15.1.0" at the newest
    When Alice applies
    Then cargo holds "ripgrep" at "15.1.0" on Alice's machine
    And the machine is reported as converged

  Scenario: A uv tool declaring an interpreter is installed into an environment built with it
    Given Alice declares the uv tool "serena-agent" built with Python "3.13"
    And the newest version of "serena-agent" that resolves is "1.7.0"
    When Alice applies
    Then uv built "serena-agent" with Python "3.13" on Alice's machine

  Scenario: A uv tool upgraded while it runs converges when its running launcher is already the new one
    Given Alice declares the uv tool "serena-agent"
    And uv holds "serena-agent" at "1.5.3" on Alice's machine
    And the newest version of "serena-agent" that resolves is "1.7.0"
    And Alice's machine is running the launcher of "serena-agent", which the upgrade leaves unchanged
    When Alice applies
    Then uv holds "serena-agent" at "1.7.0" on Alice's machine
    And the machine is reported as converged

  Scenario: A uv tool upgraded while it runs is held when the upgrade would change its running launcher
    Given Alice declares the uv tool "serena-agent"
    And uv holds "serena-agent" at "1.5.3" on Alice's machine
    And the newest version of "serena-agent" that resolves is "1.7.0"
    And Alice's machine is running the launcher of "serena-agent", which the upgrade changes
    When Alice applies
    Then 1 resource is reported as held
    And 0 resources are reported as failed
    And the machine is not reported as converged

  Scenario: A uv tool whose upgrade fails for any other reason is reported as failed
    Given Alice declares the uv tool "serena-agent"
    And uv holds "serena-agent" at "1.5.3" on Alice's machine
    And the newest version of "serena-agent" that resolves is "1.7.0"
    And upgrading "serena-agent" fails on Alice's machine
    When Alice applies
    Then 1 resource is reported as failed
    And 0 resources are reported as held
    And the machine is not reported as converged

  Scenario: A winget package declaring no version is upgraded to the newer version winget offers
    Given Alice declares the winget package "mvdan.shfmt"
    And winget holds "mvdan.shfmt" at "3.13.1" on Alice's machine
    And winget offers "mvdan.shfmt" at "3.14.1"
    When Alice applies
    Then winget holds "mvdan.shfmt" at "3.14.1" on Alice's machine
    And the machine is reported as converged

  Scenario: A winget package newer than the version declared is moved back to it
    Given Alice declares the winget package "mvdan.shfmt" at "3.13.1"
    And winget holds "mvdan.shfmt" at "3.14.1" on Alice's machine
    When Alice applies
    Then winget holds "mvdan.shfmt" at "3.13.1" on Alice's machine
    And the machine is reported as converged

  Scenario: A winget package winget does not hold is installed at the version declared
    Given Alice declares the winget package "mvdan.shfmt" at "3.13.1"
    And winget offers "mvdan.shfmt" at "3.14.1"
    When Alice applies
    Then winget holds "mvdan.shfmt" at "3.13.1" on Alice's machine
    And the machine is reported as converged

  Scenario: A winget package whose upgrade cannot replace it while it runs is held rather than failed
    Given Alice declares the winget package "mvdan.shfmt"
    And winget holds "mvdan.shfmt" at "3.13.1" on Alice's machine
    And winget offers "mvdan.shfmt" at "3.14.1"
    And winget cannot replace "mvdan.shfmt" while Alice's machine is running it
    When Alice applies
    Then 1 resource is reported as held
    And 0 resources are reported as failed
    And winget holds "mvdan.shfmt" at "3.13.1" on Alice's machine
    And the machine is not reported as converged

  Scenario: A winget package whose publisher upgrades it is held rather than failed
    Given Alice declares the winget package "Google.AndroidStudio"
    And winget holds "Google.AndroidStudio" at "2025.1.2.11" on Alice's machine
    And winget offers "Google.AndroidStudio" at "2025.1.3.7"
    And winget refuses to upgrade "Google.AndroidStudio" because its publisher upgrades it
    When Alice applies
    Then 1 resource is reported as held
    And 0 resources are reported as failed

  Scenario: A winget package whose upgrade fails for any other reason is reported as failed
    Given Alice declares the winget package "mvdan.shfmt"
    And winget holds "mvdan.shfmt" at "3.13.1" on Alice's machine
    And winget offers "mvdan.shfmt" at "3.14.1"
    And winget fails to upgrade "mvdan.shfmt" on Alice's machine
    When Alice applies
    Then 1 resource is reported as failed
    And 0 resources are reported as held

  Scenario: A dart package dart has not installed is installed from its repository directory
    Given Alice declares the dart package "coderabbit_findings" from "tools/coderabbit-findings" of "https://github.com/Alice/dotfiles.git" at "main"
    And the directory dart install writes to is on Alice's search path
    When Alice applies
    Then dart holds "coderabbit_findings" as its reference names it on Alice's machine
    And the machine is reported as converged

  Scenario: A dart package whose install is refused while it runs is held rather than failed
    Given Alice declares the dart package "coderabbit_findings" from "tools/coderabbit-findings" of "https://github.com/Alice/dotfiles.git" at "main"
    And the directory dart install writes to is on Alice's search path
    And dart cannot replace "coderabbit_findings" while Alice's machine is running it
    When Alice applies
    Then 1 resource is reported as held
    And 0 resources are reported as failed

  Scenario: A resource that cannot be read leaves the machine reported as unconverged
    Given Alice declares the winget package "Microsoft.PowerShell"
    And winget is absent from Alice's machine
    When Alice applies
    Then 1 resource is reported as blocked
    And the machine is not reported as converged

  Scenario: Withdrawing a declaration leaves what it created on the machine
    Given Alice declares the application "Neovim"
    And Neovim is installed on Alice's machine
    When Alice withdraws the declaration of "Neovim"
    And Alice applies
    Then Neovim is still installed on Alice's machine
    And the machine is reported as converged

  Scenario: A failing resource is attempted once rather than again and again
    Given Alice declares the application "Broken"
    And Broken is not installed on Alice's machine
    And installing Broken fails on Alice's machine
    When Alice applies
    Then installing Broken was attempted 1 time

  Scenario: An installer that reports success without installing is not called converged
    Given Alice declares the application "Silent"
    And Silent is not installed on Alice's machine
    And installing Silent reports success without installing anything
    When Alice applies
    Then the machine is not reported as converged
    And 1 resource is reported as not having taken

  Scenario: A crate whose binary is being executed is installed over the image moved aside
    Given Alice declares the cargo workspace in the dotfiles repository
    And the dotfiles repository has been cloned on Alice's machine
    And the workspace holds the crate "claude-session"
    And Alice's machine is executing the binary "claude-session"
    When Alice applies
    Then the machine is reported as converged
    And 1 binary is superseded on Alice's machine

  Scenario: Applying removes a binary an earlier build of the workspace left behind
    Given Alice declares the cargo workspace in the dotfiles repository
    And the dotfiles repository has been cloned on Alice's machine
    And the workspace holds the crate "stop-gate"
    And cargo installed "stop-gate" from the content the workspace holds now
    And an earlier build of the dotfiles workspace left the binary "session-census" behind
    When Alice applies
    Then the binary "session-census" is gone from where cargo installs on Alice's machine
    And the machine is reported as converged

  Scenario: A binary left behind that is being executed is removed by moving it aside
    Given Alice declares the cargo workspace in the dotfiles repository
    And the dotfiles repository has been cloned on Alice's machine
    And the workspace holds the crate "stop-gate"
    And cargo installed "stop-gate" from the content the workspace holds now
    And an earlier build of the dotfiles workspace left the binary "session-census" behind
    And Alice's machine is executing the binary "session-census"
    When Alice applies
    Then the binary "session-census" is gone from where cargo installs on Alice's machine
    And 1 binary is superseded on Alice's machine
    And the machine is reported as converged

  Scenario: A binary left behind that cannot be moved aside leaves the machine unconverged
    Given Alice declares the cargo workspace in the dotfiles repository
    And the dotfiles repository has been cloned on Alice's machine
    And the workspace holds the crate "stop-gate"
    And cargo installed "stop-gate" from the content the workspace holds now
    And an earlier build of the dotfiles workspace left the binary "session-census" behind
    And Alice's machine is executing the binary "session-census" and will not release it
    When Alice applies
    Then the binary "session-census" is still where cargo installs on Alice's machine
    And the machine is not reported as converged

  Scenario: Applying keeps a binary built from a commit no declared clone holds and names it
    Given Alice declares the cargo workspace in the dotfiles repository
    And the dotfiles repository has been cloned on Alice's machine
    And the workspace holds the crate "stop-gate"
    And cargo installed "stop-gate" from the content the workspace holds now
    And a build from a commit no declared clone holds left the binary "session-census" where cargo installs
    When Alice applies
    Then the binary "session-census" is still where cargo installs on Alice's machine
    And the run reports a notice mentioning "session-census 0123456789abcdef0123456789abcdef01234567"
    And the machine is reported as converged

  Scenario: Applying hands a member cargo recorded over to the commit its binary reports
    Given Alice declares the cargo workspace in the dotfiles repository
    And the dotfiles repository has been cloned on Alice's machine
    And the workspace holds the crate "stop-gate"
    And cargo installed "stop-gate" from the content the workspace holds now
    And cargo records "stop-gate" as installed from the dotfiles repository
    When Alice applies
    Then cargo no longer records "stop-gate" on Alice's machine
    And the binary "stop-gate" is still where cargo installs on Alice's machine
    And the machine is reported as converged

  Scenario: A record cargo holds whose binary is already gone is still handed over
    Given Alice declares the cargo workspace in the dotfiles repository
    And the dotfiles repository has been cloned on Alice's machine
    And the workspace holds the crate "stop-gate"
    And cargo installed "stop-gate" from the content the workspace holds now
    And cargo records "session-census" as installed from the dotfiles repository
    When Alice applies
    Then cargo no longer records "session-census" on Alice's machine
    And the machine is reported as converged

  Scenario: A record of a repository no workspace declares is left with cargo
    Given Alice declares the cargo workspace in the dotfiles repository
    And the dotfiles repository has been cloned on Alice's machine
    And the workspace holds the crate "stop-gate"
    And cargo installed "stop-gate" from the content the workspace holds now
    And cargo records "session-census" as installed from Bob's tools repository
    When Alice applies
    Then cargo still records "session-census" on Alice's machine
    And the machine is reported as converged

  Scenario: A record cargo refuses to give up leaves the machine unconverged
    Given Alice declares the cargo workspace in the dotfiles repository
    And the dotfiles repository has been cloned on Alice's machine
    And the workspace holds the crate "stop-gate"
    And cargo installed "stop-gate" from the content the workspace holds now
    And cargo records "stop-gate" as installed from the dotfiles repository
    And cargo refuses to uninstall anything on Alice's machine
    When Alice applies
    Then cargo still records "stop-gate" on Alice's machine
    And the binary "stop-gate" is still where cargo installs on Alice's machine
    And the machine is not reported as converged

  Scenario: A binary that will not be moved aside is reported as held rather than as failed
    Given Alice declares the cargo workspace in the dotfiles repository
    And the dotfiles repository has been cloned on Alice's machine
    And the workspace holds the crate "session-mining"
    And Alice's machine is executing the binary "session-mining" and will not release it
    When Alice applies
    Then 1 resource is reported as held
    And 0 resources are reported as failed
    And the machine is not reported as converged

  Scenario: A held resource is attempted once rather than again on every later pass
    Given Alice declares the cargo workspace in the dotfiles repository
    And the dotfiles repository has been cloned on Alice's machine
    And the workspace holds the crate "session-mining"
    And Alice's machine is executing the binary "session-mining" and will not release it
    And Alice declares the application "Neovim"
    And Neovim is not installed on Alice's machine
    When Alice applies
    Then Neovim is installed on Alice's machine
    And replacing the binary "session-mining" was tried 1 time

  Scenario: A command without a presence check is attempted once rather than on every pass
    Given Alice declares the command "refresh-completions" with no presence check
    When Alice applies
    Then the command "refresh-completions" was run 1 time
    And the machine is reported as converged

  Scenario: A command declared twice is run once
    Given Alice declares the command "refresh-completions" with no presence check
    And Alice's employer's configuration declares the command "refresh-completions" with no presence check
    When Alice applies
    Then the command "refresh-completions" was run 1 time
    And the machine is reported as converged

  Scenario: Two configurations declaring different commands have both of them run
    Given Alice declares the command "refresh-completions" with no presence check
    And Alice's employer's configuration declares the command "sync-secrets" with no presence check
    When Alice applies
    Then the command "refresh-completions" was run 1 time
    And the command "sync-secrets" was run 1 time
    And the machine is reported as converged

  Scenario: Applying removes the binary an earlier run moved aside
    Given Alice declares the application "Neovim"
    And Neovim is installed on Alice's machine
    And an earlier run superseded the binary "claude-session" on Alice's machine
    When Alice applies
    Then 0 binaries are superseded on Alice's machine

  Scenario: Applying removes an image an earlier run left in the tool's own directory too
    Given Alice declares the application "Neovim"
    And Neovim is installed on Alice's machine
    And an earlier run superseded the configurator's own binary on Alice's machine
    When Alice applies
    Then 0 binaries are superseded on Alice's machine

  Scenario: A binary still being executed survives the sweep rather than failing the run
    Given Alice declares the application "Neovim"
    And Neovim is installed on Alice's machine
    And Alice's machine is executing the binary "tool-use-statistics"
    And an earlier run superseded the binary "tool-use-statistics" on Alice's machine
    When Alice applies
    Then 1 binary is superseded on Alice's machine
    And the machine is reported as converged

  Scenario: Planning reports the binary an earlier run moved aside and removes nothing
    Given an earlier run superseded the binary "claude-session" on Alice's machine
    When Alice plans
    Then the change set mentions "claude-session"
    And 1 binary is superseded on Alice's machine

  Scenario: A real file where a link should go is reported rather than deleted
    Given Alice's configurations come from the dotfiles repository
    And Alice declares the symlink "gitconfig/.gitconfig" at ".gitconfig"
    And the dotfiles repository holds "gitconfig/.gitconfig"
    And Alice already has a file of her own at ".gitconfig"
    When Alice applies
    Then Alice's own file at ".gitconfig" is still there
    And 1 resource is reported as failed

  Scenario: Applying removes a dead link into the dotfiles repository that nothing declares any more
    Given Alice's configurations come from the dotfiles repository
    And Alice declares the symlink "claude/agents/reviewer.md" at ".claude/agents/reviewer.md"
    And the dotfiles repository holds "claude/agents/reviewer.md"
    And the dotfiles repository has been cloned on Alice's machine
    And ".claude/agents/retired.md" links to "claude/agents/retired.md", which the dotfiles repository no longer holds
    When Alice applies
    Then nothing is linked at ".claude/agents/retired.md"
    And the link ".claude/agents/reviewer.md" points into the dotfiles repository
    And the machine is reported as converged

  Scenario: Planning names a dead link it would remove and removes nothing
    Given Alice's configurations come from the dotfiles repository
    And Alice declares the symlink "claude/agents/reviewer.md" at ".claude/agents/reviewer.md"
    And the dotfiles repository holds "claude/agents/reviewer.md"
    And the dotfiles repository has been cloned on Alice's machine
    And ".claude/agents/retired.md" links to "claude/agents/retired.md", which the dotfiles repository no longer holds
    When Alice plans
    Then the change set mentions ".claude/agents/retired.md"
    And nothing on Alice's machine has changed

  Scenario: A link nothing declares whose target the dotfiles repository still holds is left alone
    Given Alice's configurations come from the dotfiles repository
    And Alice declares the symlink "claude/agents/reviewer.md" at ".claude/agents/reviewer.md"
    And the dotfiles repository holds "claude/agents/reviewer.md"
    And the dotfiles repository has been cloned on Alice's machine
    And ".claude/agents/own.md" links to "claude/agents/own.md", which the dotfiles repository still holds
    When Alice applies
    Then ".claude/agents/own.md" still links to "claude/agents/own.md" in the dotfiles repository
    And the machine is reported as converged

  Scenario: A dead link into somewhere other than a declared repository is left alone
    Given Alice's configurations come from the dotfiles repository
    And Alice declares the symlink "claude/agents/reviewer.md" at ".claude/agents/reviewer.md"
    And the dotfiles repository holds "claude/agents/reviewer.md"
    And the dotfiles repository has been cloned on Alice's machine
    And ".claude/agents/borrowed.md" links to "borrowed.md" in Alice's home, which no longer holds it
    When Alice applies
    Then ".claude/agents/borrowed.md" still links to "borrowed.md" in Alice's home
    And the machine is reported as converged

  Scenario: A dead link in a directory holding no declared link is never found
    Given Alice's configurations come from the dotfiles repository
    And Alice declares the symlink "claude/agents/reviewer.md" at ".claude/agents/reviewer.md"
    And the dotfiles repository holds "claude/agents/reviewer.md"
    And the dotfiles repository has been cloned on Alice's machine
    And ".config/retired.toml" links to "config/retired.toml", which the dotfiles repository no longer holds
    When Alice applies
    Then ".config/retired.toml" still links to "config/retired.toml" in the dotfiles repository
    And the machine is reported as converged

  Scenario: A dead link that will not be removed leaves the machine unconverged
    Given Alice's configurations come from the dotfiles repository
    And Alice declares the symlink "claude/agents/reviewer.md" at ".claude/agents/reviewer.md"
    And the dotfiles repository holds "claude/agents/reviewer.md"
    And the dotfiles repository has been cloned on Alice's machine
    And ".claude/agents/retired.md" links to "claude/agents/retired.md", which the dotfiles repository no longer holds
    And links refuse to be removed on Alice's machine
    When Alice applies
    Then ".claude/agents/retired.md" still links to "claude/agents/retired.md" in the dotfiles repository
    And the machine is not reported as converged

  Scenario: A symlink sourced in a declared repository links into that repository's clone
    Given Alice declares the repository "Alice/notes"
    And Alice declares the symlink "plugins/common" in "Alice/notes" at ".claude/skills/common"
    And the clone of "Alice/notes" holds "plugins/common"
    When Alice applies
    Then the link ".claude/skills/common" resolves to "plugins/common" inside the clone of "Alice/notes"
    And the machine is reported as converged

  Scenario: A symlink sourced in a repository that is not yet cloned waits for its clone
    Given Alice declares the repository "Alice/notes"
    And Alice declares the symlink "plugins/common" in "Alice/notes" at ".claude/skills/common"
    When Alice plans
    Then the change set reports 1 blocked resource
    And the change set mentions "plugins/common in Alice/notes"
    And the change set mentions "Alice/notes has not been cloned"

  Scenario: A symlink sourced in a repository already cloned is not held back
    Given Alice declares the repository "Alice/notes"
    And Alice declares the symlink "plugins/common" in "Alice/notes" at ".claude/skills/common"
    And the clone of "Alice/notes" holds "plugins/common"
    And "Alice/notes" has been cloned on Alice's machine
    When Alice plans
    Then the change set reports 0 blocked resources

  Scenario: A symlink whose repository holds nothing at its source fails naming that repository
    Given Alice declares the repository "Alice/notes"
    And Alice declares the symlink "plugins/common" in "Alice/notes" at ".claude/skills/common"
    When Alice applies
    Then 1 resource is reported as failed
    And the run reports a failure mentioning "Alice/notes holds nothing at"

  Scenario: Applying removes a dead link into a repository a symlink is sourced in
    Given Alice declares the repository "Alice/notes"
    And Alice declares the symlink "plugins/common" in "Alice/notes" at ".claude/skills/common"
    And the clone of "Alice/notes" holds "plugins/common"
    And "Alice/notes" has been cloned on Alice's machine
    And ".claude/skills/retired" links to "plugins/retired" inside the clone of "Alice/notes", which no longer holds it
    When Alice applies
    Then nothing is linked at ".claude/skills/retired"
    And the machine is reported as converged

  Scenario: A dead link into a declared repository no symlink is sourced in is left alone
    Given Alice declares the repository "Alice/notes"
    And Alice declares the repository "Alice/archive"
    And Alice declares the symlink "plugins/common" in "Alice/notes" at ".claude/skills/common"
    And the clone of "Alice/notes" holds "plugins/common"
    And "Alice/notes" has been cloned on Alice's machine
    And "Alice/archive" has been cloned on Alice's machine
    And ".claude/skills/retired" links to "plugins/retired" inside the clone of "Alice/archive", which no longer holds it
    When Alice applies
    Then the link ".claude/skills/retired" resolves to "plugins/retired" inside the clone of "Alice/archive"

  Scenario: A repository the work configuration declares is cloned as the work account
    Given Alice's employer's configuration declares the repository "Employer/tooling"
    When Alice applies
    Then "Employer/tooling" is cloned as "Employer"

  Scenario: A repository declaring no depth is cloned with its whole history
    Given Alice declares the repository "Alice/notes"
    When Alice applies
    Then the clone of "Alice/notes" holds its whole history

  Scenario: A repository declaring a depth is cloned holding only that much history
    Given Alice declares the repository "flutter/flutter" at a depth of 1
    When Alice applies
    Then the clone of "flutter/flutter" holds 1 commit of history

  Scenario: A clone already made shallow is deepened to its whole history
    Given Alice declares the repository "Alice/notes"
    And "Alice/notes" is already cloned on Alice's machine at a depth of 1
    When Alice applies
    Then the clone of "Alice/notes" holds its whole history

  Scenario: A repository declaring a branch is cloned at the tip of it
    Given Alice declares the repository "flutter/flutter" on the branch "stable"
    When Alice applies
    Then the clone of "flutter/flutter" is at the tip of "stable"
    And the clone of "flutter/flutter" holds its whole history
    And the machine is reported as converged

  Scenario: A repository declaring a branch and a depth is cloned at the tip holding only that much history
    Given Alice declares the repository "flutter/flutter" on the branch "stable" at a depth of 1
    When Alice applies
    Then the clone of "flutter/flutter" is at the tip of "stable"
    And the clone of "flutter/flutter" holds 1 commit of history
    And the machine is reported as converged

  Scenario: A clone on "master" is switched to "stable" where "stable" is declared
    Given Alice declares the repository "flutter/flutter" on the branch "stable"
    And "flutter/flutter" is already cloned on Alice's machine at the tip of "master"
    When Alice applies
    Then the clone of "flutter/flutter" is at the tip of "stable"
    And the machine is reported as converged

  Scenario: A clone behind the tip of the branch declared is brought to it
    Given Alice declares the repository "flutter/flutter" on the branch "stable"
    And "flutter/flutter" is already cloned on Alice's machine behind the tip of "stable"
    When Alice applies
    Then the clone of "flutter/flutter" is at the tip of "stable"
    And the machine is reported as converged

  Scenario: A shallow clone is brought to the tip keeping the depth declared
    Given Alice declares the repository "flutter/flutter" on the branch "stable" at a depth of 1
    And "flutter/flutter" is already cloned on Alice's machine at a depth of 1
    And "flutter/flutter" is already cloned on Alice's machine behind the tip of "stable"
    When Alice applies
    Then the clone of "flutter/flutter" is at the tip of "stable"
    And the clone of "flutter/flutter" holds 1 commit of history
    And the machine is reported as converged

  Scenario: A shallow clone on "master" is switched to "stable" and deepened by one apply where no depth is declared
    Given Alice declares the repository "flutter/flutter" on the branch "stable"
    And "flutter/flutter" is already cloned on Alice's machine at a depth of 1
    And "flutter/flutter" is already cloned on Alice's machine at the tip of "master"
    When Alice applies
    Then the clone of "flutter/flutter" is at the tip of "stable"
    And the clone of "flutter/flutter" holds its whole history
    And the machine is reported as converged

  Scenario: A clone holding uncommitted changes is held as it was
    Given Alice declares the repository "flutter/flutter" on the branch "stable"
    And "flutter/flutter" is already cloned on Alice's machine at the tip of "master"
    And the clone of "flutter/flutter" holds uncommitted changes
    When Alice applies
    Then 1 resource is reported as held
    And the clone of "flutter/flutter" is reported as held for its uncommitted changes
    And nothing on Alice's machine has changed
    And the machine is not reported as converged

  Scenario: A clone holding commits found nowhere else is held as it was
    Given Alice declares the repository "flutter/flutter" on the branch "stable"
    And "flutter/flutter" is already cloned on Alice's machine behind the tip of "stable"
    And the "stable" of the clone of "flutter/flutter" holds a commit found nowhere else
    When Alice applies
    Then 1 resource is reported as held
    And the clone of "flutter/flutter" is reported as held for the commits only its "stable" holds
    And nothing on Alice's machine has changed
    And the machine is not reported as converged

  Scenario: A clone that is held is not deepened
    Given Alice declares the repository "flutter/flutter" on the branch "stable"
    And "flutter/flutter" is already cloned on Alice's machine at a depth of 1
    And "flutter/flutter" is already cloned on Alice's machine at the tip of "master"
    And the clone of "flutter/flutter" holds uncommitted changes
    When Alice applies
    Then 1 resource is reported as held
    And the clone of "flutter/flutter" holds 1 commit of history

  Scenario: An application the work configuration declares is installed as the work account
    Given Alice's employer's configuration declares the application "tooling" released by "Vendor/tooling"
    And the latest release of "Vendor/tooling" is "v1.0.0"
    When Alice applies
    Then "tooling" is installed as "Employer"

  Scenario: A server claude does not hold yet is registered as Alice declared it
    Given Alice declares the claude mcp server "serena"
    When Alice applies
    Then claude holds "serena" as Alice declared it
    And the machine is reported as converged

  Scenario: A server claude starts with other arguments is re-registered with the declared ones
    Given Alice declares the claude mcp server "serena"
    And claude holds "serena" started with "start-mcp-server --context ide" on Alice's machine
    When Alice applies
    Then claude holds "serena" as Alice declared it
    And the machine is reported as converged

  Scenario: A registration claude will not add leaves the name it was freed from holding nothing
    Given Alice declares the claude mcp server "serena"
    And claude holds "serena" started with "start-mcp-server --context ide" on Alice's machine
    And claude refuses to add "serena" on Alice's machine
    When Alice applies
    Then claude holds no server "serena"
    And the run reports a failure mentioning "claude now holds no server under that name"
    And the machine is not reported as converged

  Scenario: A registration claude will not add where it held none is not reported as losing one
    Given Alice declares the claude mcp server "serena"
    And claude refuses to add "serena" on Alice's machine
    When Alice applies
    Then the run reports no failure mentioning "was removed to make way"
    And the machine is not reported as converged

  Scenario: Applying sets an environment variable the machine did not have
    Given Alice declares the environment variable "EDITOR" as "nvim"
    When Alice applies
    Then "EDITOR" is set to "nvim" on Alice's machine

  Scenario: Applying puts a declared directory on Alice's own search path
    Given Alice declares the search path entry "tools/bin" under her home directory
    When Alice applies
    Then "tools/bin" is on Alice's own search path

  Scenario: A directory the machine-wide search path carries is not added to Alice's own
    Given Alice declares the search path entry "tools/bin" under her home directory
    And "tools/bin" is already on the machine-wide search path
    When Alice applies
    Then "tools/bin" is not on Alice's own search path

  Scenario: A directory inside a repository reaches the search path as the path of its clone
    Given Alice declares the search path entry "bin" in the repository "flutter/flutter"
    When Alice applies
    Then "bin" inside the clone of "flutter/flutter" is on Alice's own search path

  Scenario: Applying puts the directory this program installs binaries into on the search path
    Given nothing is on Alice's search path
    When Alice applies
    Then the directory this program installs binaries into is on Alice's own search path

  Scenario: Applying gives a machine with no manifest one naming where it keeps its repositories
    Given Alice's machine holds no manifest
    When Alice applies
    Then Alice's machine holds a manifest naming the repositories directory "Personal"

  Scenario: A work machine's manifest names the tree that machine's own repositories sit in
    Given Alice's employer's configuration declares the repository "Employer/tooling"
    When Alice applies
    Then Alice's machine holds a manifest naming the repositories directory "Work"

  Scenario: Applying records in the machine's manifest how many slots a bank holds
    Given Alice's machine holds no manifest
    And Alice has a configuration for every machine linking ".gitconfig" to "gitconfig/.gitconfig"
    And Alice has a configuration for personal machines giving each bank 2 slots
    And Alice's checkout holds "gitconfig/.gitconfig"
    When Alice applies her configurations for a personal machine
    Then Alice's machine holds a manifest giving each bank 2 slots

  Scenario: A notice Alice declared is reported by an apply and not only by a plan
    Given Alice declares the notice "Sync the Android Studio settings repository"
    And Alice declares the application "Neovim"
    And Neovim is installed on Alice's machine
    When Alice applies
    Then the run reports a notice mentioning "Sync the Android Studio settings repository"

  Scenario: An environment change is reported as reaching no process already running
    Given Alice declares the environment variable "EDITOR" as "nvim"
    When Alice applies
    Then the run reports a notice mentioning "open a new one"

  Scenario: A configuration its source cannot rewrite is announced rather than rewritten
    Given Alice declares the application "Neovim"
    And Neovim is installed on Alice's machine
    And Alice's configuration is a generation back in a source that cannot be written
    When Alice applies
    Then the run reports a notice mentioning "everywhere.dotconfig.json"
    And the run reports a notice mentioning "stops being read"
    And Alice's configuration was not rewritten

  Scenario: A directory the run already carries is not put on the search path a second time
    Given nothing is on Alice's search path
    And Alice declares the search path entry ".dotfiles_configurator/bin" under her home directory
    When Alice applies
    Then ".dotfiles_configurator/bin" is on Alice's own search path exactly once

  Scenario: Two declarations differing only in case put one directory on the search path
    Given Alice declares the search path entry "tools/bin" under her home directory
    And Alice declares the search path entry "Tools/Bin" under her home directory
    When Alice applies
    Then "tools/bin" is on Alice's own search path exactly once

  Scenario: A source named relative to where Alice runs links into the checkout it names
    Given Alice has a configuration for every machine linking ".gitconfig" to "gitconfig/.gitconfig"
    And Alice has a configuration for personal machines linking ".npmrc" to "npm/.npmrc"
    And Alice's checkout holds "gitconfig/.gitconfig"
    And Alice's checkout holds "npm/.npmrc"
    And Alice names her configurations relative to the checkout she runs in
    When Alice applies her configurations for a personal machine
    Then the link ".gitconfig" resolves to "gitconfig/.gitconfig" in Alice's checkout

  Scenario: An estate's folder is linked at its directory beside the machine's manifest
    Given Alice has a configuration for every machine declaring the estate "personal"
    And the estate "personal" keys the owners "Alice"
    And Alice has a configuration for personal machines linking ".npmrc" to "npm/.npmrc"
    And Alice's checkout holds "npm/.npmrc"
    When Alice applies her configurations for a personal machine
    Then the link ".dotconfig/estates/personal" resolves to "estates/personal" in Alice's checkout

  Scenario: An estate's link already targeting its folder is converged
    Given Alice has a configuration for every machine declaring the estate "personal"
    And the estate "personal" keys the owners "Alice"
    And Alice has a configuration for personal machines linking ".npmrc" to "npm/.npmrc"
    And the link ".dotconfig/estates/personal" already resolves to "estates/personal" in Alice's checkout
    When Alice plans her configurations for a personal machine
    Then the link ".dotconfig/estates/personal" is planned as converged

  Scenario: An apply naming no machine applies the class and the sources the last apply recorded
    Given Alice's last apply was for a work machine reading "github:Employer/dotfiles/config"
    When Alice applies naming neither a machine nor a source
    Then the apply is for a work machine reading "github:Employer/dotfiles/config"

  Scenario: An apply naming no machine on a machine no apply has recorded is refused as an apply
    Given Alice's machine holds no manifest
    When Alice applies naming neither a machine nor a source
    Then applying is refused
    And the refusal mentions "An apply naming no machine"
