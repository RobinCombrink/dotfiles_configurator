Feature: Planning what a machine needs

  A change set says what would change, what is already true, and what cannot be read yet.
  Producing one never changes the machine it describes.

  Scenario: A declared application that is not installed is reported as a change
    Given Alice declares the application "Neovim"
    And Neovim is not installed on Alice's machine
    When Alice plans
    Then the change set reports 1 change
    And the change set mentions "Neovim"

  Scenario: A declared application that is already installed is reported as converged
    Given Alice declares the application "Neovim"
    And Neovim is installed on Alice's machine
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports the machine as converged

  Scenario: An application checked by a path is reported as converged once that path is there
    Given Alice declares the application "Neovim" checked by the path ".local/share/nvim"
    And ".local/share/nvim" is on Alice's machine
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports the machine as converged

  Scenario: A shallow clone of a repository declaring no depth is reported as a change
    Given Alice declares the repository "Alice/notes"
    And "Alice/notes" is already cloned on Alice's machine at a depth of 1
    When Alice plans
    Then the change set reports 1 change
    And the change set reports the clone of "Alice/notes" as shallow

  Scenario: A shallow clone of a repository declaring a depth is reported as converged
    Given Alice declares the repository "flutter/flutter" at a depth of 1
    And "flutter/flutter" is already cloned on Alice's machine at a depth of 1
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports the machine as converged

  Scenario: A clone on "master" is reported as a change where "stable" is declared
    Given Alice declares the repository "flutter/flutter" on the branch "stable"
    And "flutter/flutter" is already cloned on Alice's machine at the tip of "master"
    When Alice plans
    Then the change set reports 1 change
    And the change set reports the clone of "flutter/flutter" as on "master" rather than "stable"
    And nothing on Alice's machine has changed

  Scenario: A clone with no branch checked out is reported as a change
    Given Alice declares the repository "flutter/flutter" on the branch "stable"
    And "flutter/flutter" is already cloned on Alice's machine with no branch checked out
    When Alice plans
    Then the change set reports 1 change
    And the change set reports the clone of "flutter/flutter" as on no branch rather than "stable"

  Scenario: A clone behind the tip of the branch declared is reported as a change
    Given Alice declares the repository "flutter/flutter" on the branch "stable"
    And "flutter/flutter" is already cloned on Alice's machine behind the tip of "stable"
    When Alice plans
    Then the change set reports 1 change
    And the change set reports the clone of "flutter/flutter" as behind the tip of "stable"
    And nothing on Alice's machine has changed

  Scenario: A clone at the tip of the branch declared is reported as converged
    Given Alice declares the repository "flutter/flutter" on the branch "stable"
    And "flutter/flutter" is already cloned on Alice's machine at the tip of "stable"
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports the machine as converged

  Scenario: A shallow clone at the tip of the branch declared is reported as converged where a depth is declared
    Given Alice declares the repository "flutter/flutter" on the branch "stable" at a depth of 1
    And "flutter/flutter" is already cloned on Alice's machine at a depth of 1
    And "flutter/flutter" is already cloned on Alice's machine at the tip of "stable"
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports the machine as converged

  Scenario: A shallow clone at the tip of the branch declared is reported as a change where no depth is declared
    Given Alice declares the repository "flutter/flutter" on the branch "stable"
    And "flutter/flutter" is already cloned on Alice's machine at a depth of 1
    And "flutter/flutter" is already cloned on Alice's machine at the tip of "stable"
    When Alice plans
    Then the change set reports 1 change
    And the change set reports the clone of "flutter/flutter" as shallow

  Scenario: A clone whose origin does not say where the branch declared is cannot be read
    Given Alice declares the repository "flutter/flutter" on the branch "stable"
    And "flutter/flutter" is already cloned on Alice's machine at the tip of "stable"
    And the origin of the clone of "flutter/flutter" does not answer
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports 1 blocked resource
    And the change set reports the branches of the origin of "flutter/flutter" as unlisted

  Scenario: A clone behind the tip of "master" is reported as converged where no branch is declared
    Given Alice declares the repository "flutter/flutter"
    And "flutter/flutter" is already cloned on Alice's machine behind the tip of "master"
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports the machine as converged

  Scenario: An application checked by a path the machine lacks is reported as a change
    Given Alice declares the application "Neovim" checked by the path ".local/share/nvim"
    When Alice plans
    Then the change set reports 1 change
    And the change set mentions "Neovim"

  Scenario Outline: An application found at either of its paths is converged naming the one that answered
    Given Alice declares the application "Docker" checked by the paths "Programs/Docker" and "AppData/Docker"
    And "<found>" is on Alice's machine
    When Alice plans
    Then the change set reports the machine as converged
    And the change set names "<found>" as the candidate that answered for "Docker"

    Examples:
      | found           |
      | Programs/Docker |
      | AppData/Docker  |

  Scenario: An application at none of its paths is reported as a change naming every one
    Given Alice declares the application "Docker" checked by the paths "Programs/Docker" and "AppData/Docker"
    When Alice plans
    Then the change set reports 1 change
    And the change set reports "Docker" as at none of the paths "Programs/Docker" and "AppData/Docker"

  Scenario: A released binary the machine does not have is reported as a change
    Given Alice declares the released binary "rg.exe" from "BurntSushi/ripgrep"
    And the latest release of "BurntSushi/ripgrep" is "v15.1.0"
    When Alice plans
    Then the change set reports 1 change
    And the change set reports "rg" as not installed where the latest release is "15.1.0"

  Scenario: A released binary at the version of the latest release is reported as converged
    Given Alice declares the released binary "rg.exe" from "BurntSushi/ripgrep"
    And the latest release of "BurntSushi/ripgrep" is "v15.1.0"
    And "rg.exe" is installed and reports "ripgrep 15.1.0"
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports the machine as converged

  Scenario: A released binary behind the latest release is a change naming both versions
    Given Alice declares the released binary "rg.exe" from "BurntSushi/ripgrep"
    And the latest release of "BurntSushi/ripgrep" is "v15.1.0"
    And "rg.exe" is installed and reports "ripgrep 14.0.0"
    When Alice plans
    Then the change set reports 1 change
    And the change set reports "rg" at "14.0.0" behind the latest release at "15.1.0"

  Scenario: A binary printing its version somewhere else than declared is refused, not misread
    Given Alice declares the released binary "rg.exe" from "BurntSushi/ripgrep"
    And the latest release of "BurntSushi/ripgrep" is "v15.1.0"
    And "rg.exe" is installed and reports "ripgrep version 15.1.0"
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports 1 blocked resource
    And the change set reports "rg" as blocked because it printed "version" where its version belongs
    And the change set does not report the machine as converged

  Scenario: A released binary printing its version as a key and a value is read as the value
    Given Alice declares the released binary "rg.exe" from "BurntSushi/ripgrep"
    And the latest release of "BurntSushi/ripgrep" is "v15.1.0"
    And "rg.exe" is installed and reports "ripgrep version=15.1.0,"
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports the machine as converged

  Scenario: A released binary from a repository that has published nothing is blocked rather than a change
    Given Alice declares the released binary "rg.exe" from "BurntSushi/ripgrep"
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports 1 blocked resource
    And the change set reports "rg" as blocked because "BurntSushi/ripgrep" has published no release

  Scenario: A released binary whose repository cannot be asked is blocked rather than a change
    Given Alice declares the released binary "rg.exe" from "BurntSushi/ripgrep"
    And "BurntSushi/ripgrep" cannot be asked for its latest release
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports 1 blocked resource
    And the change set does not report the machine as converged

  Scenario: A build behind its own latest release is a change no configuration declared
    Given a newer configurator than this machine holds has been released
    When Alice plans
    Then the change set reports 1 change
    And the change set mentions "dotfiles_configurator"

  Scenario: A build at its own latest release is reported as converged
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports the machine as converged

  Scenario: A declared package that the manager already holds is reported as converged
    Given Alice declares the winget package "Microsoft.PowerShell"
    And winget holds "Microsoft.PowerShell" on Alice's machine
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports the machine as converged

  Scenario: A declared package the manager does not hold is reported as a change
    Given Alice declares the winget package "Microsoft.PowerShell"
    When Alice plans
    Then the change set reports 1 change

  Scenario: One package the manager holds does not make another one look held
    Given Alice declares the winget package "Microsoft.PowerShell"
    And Alice declares the winget package "Git.Git"
    And winget holds "Microsoft.PowerShell" on Alice's machine
    When Alice plans
    Then the change set reports 1 change
    And the change set mentions "Git.Git"

  Scenario: A package winget finds only when asked for it by identifier is reported as converged
    Given Alice declares the winget package "Google.AndroidStudio"
    And winget holds "Google.AndroidStudio" on Alice's machine, found only when asked for it by identifier
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports the machine as converged

  Scenario: A package winget cannot be asked about by identifier is blocked rather than read as absent
    Given Alice declares the winget package "Microsoft.PowerShell"
    And winget cannot be asked about "Microsoft.PowerShell" by identifier on Alice's machine
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports 1 blocked resource

  Scenario: A winget package declaring no version that winget offers a newer version of is a change naming both versions
    Given Alice declares the winget package "mvdan.shfmt"
    And winget holds "mvdan.shfmt" at "3.13.1" on Alice's machine
    And winget offers "mvdan.shfmt" at "3.14.1"
    When Alice plans
    Then the change set reports 1 change
    And the change set reports "mvdan.shfmt" at "3.13.1" where winget offers "3.14.1"

  Scenario: A winget package declaring a version is converged at that version whatever winget offers
    Given Alice declares the winget package "mvdan.shfmt" at "3.13.1"
    And winget holds "mvdan.shfmt" at "3.13.1" on Alice's machine
    And winget offers "mvdan.shfmt" at "3.14.1"
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports the machine as converged

  Scenario: A winget package newer than the version declared is a change naming both versions
    Given Alice declares the winget package "mvdan.shfmt" at "3.13.1"
    And winget holds "mvdan.shfmt" at "3.14.1" on Alice's machine
    When Alice plans
    Then the change set reports 1 change
    And the change set reports "mvdan.shfmt" at "3.14.1" where "3.13.1" is declared

  Scenario: A winget package declaring no version is blocked rather than converged when winget cannot list its upgrades
    Given Alice declares the winget package "mvdan.shfmt"
    And winget holds "mvdan.shfmt" at "3.13.1" on Alice's machine
    And winget cannot list what it would upgrade on Alice's machine
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports 1 blocked resource
    And the change set does not report the machine as converged

  Scenario: A package whose manager is absent is reported as blocked rather than as drift
    Given Alice declares the winget package "Microsoft.PowerShell"
    And winget is absent from Alice's machine
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports 1 blocked resource
    And the change set does not report the machine as converged

  Scenario: A package whose manager cannot be read is reported as blocked rather than as drift
    Given Alice declares the winget package "Microsoft.PowerShell"
    And winget cannot be read on Alice's machine
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports 1 blocked resource
    And the change set does not report the machine as converged

  Scenario: A listing whose columns cannot be located is blocked rather than read as absent
    Given Alice declares the winget package "Microsoft.PowerShell"
    And winget lists its packages without the columns that name them
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports 1 blocked resource
    And the change set does not report the machine as converged

  Scenario: A uv tool at the newest version that resolves is reported as converged
    Given Alice declares the uv tool "serena-agent"
    And uv holds "serena-agent" at "1.7.0" on Alice's machine
    And the newest version of "serena-agent" that resolves is "1.7.0"
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports the machine as converged

  Scenario: A uv tool behind the newest version that resolves is a change naming both versions
    Given Alice declares the uv tool "serena-agent"
    And uv holds "serena-agent" at "1.5.3" on Alice's machine
    And the newest version of "serena-agent" that resolves is "1.7.0"
    When Alice plans
    Then the change set reports 1 change
    And the change set reports "serena-agent" at "1.5.3" where "1.7.0" is the newest that resolves

  Scenario: A uv tool declaring a version is converged at it whatever newer version resolves
    Given Alice declares the uv tool "serena-agent" at "1.5.3"
    And uv holds "serena-agent" at "1.5.3" on Alice's machine
    And the newest version of "serena-agent" that resolves is "1.7.0"
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports the machine as converged

  Scenario: A uv tool at another version than declared is a change naming both versions
    Given Alice declares the uv tool "serena-agent" at "1.5.3"
    And uv holds "serena-agent" at "1.7.0" on Alice's machine
    When Alice plans
    Then the change set reports 1 change
    And the change set reports "serena-agent" at "1.7.0" where "1.5.3" is declared

  Scenario: A uv tool uv does not hold is reported as a change
    Given Alice declares the uv tool "serena-agent"
    And the newest version of "serena-agent" that resolves is "1.7.0"
    When Alice plans
    Then the change set reports 1 change
    And the change set mentions "serena-agent"

  Scenario: A uv tool whose newest version cannot be asked for is blocked rather than converged
    Given Alice declares the uv tool "serena-agent"
    And uv holds "serena-agent" at "1.7.0" on Alice's machine
    And uv cannot reach the index its tools resolve against on Alice's machine
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports 1 blocked resource
    And the change set does not report the machine as converged

  Scenario: A .NET tool installed at a newer version than declared is a change naming both versions
    Given Alice declares the .NET tool "dotnet-stryker" at "5.0.0"
    And dotnet holds "dotnet-stryker" at "5.1.0" on Alice's machine
    When Alice plans
    Then the change set reports 1 change
    And the change set reports "dotnet-stryker" at "5.1.0" where "5.0.0" is declared

  Scenario: A .NET tool installed at an older version than declared is a change naming both versions
    Given Alice declares the .NET tool "dotnet-stryker" at "5.0.0"
    And dotnet holds "dotnet-stryker" at "4.8.1" on Alice's machine
    When Alice plans
    Then the change set reports 1 change
    And the change set reports "dotnet-stryker" at "4.8.1" where "5.0.0" is declared

  Scenario: A .NET tool at its declared version is converged whatever newer version NuGet publishes
    Given Alice declares the .NET tool "dotnet-stryker" at "5.0.0"
    And dotnet holds "dotnet-stryker" at "5.0.0" on Alice's machine
    And NuGet publishes "dotnet-stryker" at "5.1.0" at the newest
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports the machine as converged

  Scenario: A .NET tool declaring no version behind the newest NuGet publishes is a change naming both versions
    Given Alice declares the .NET tool "csharp-ls"
    And dotnet holds "csharp-ls" at "0.28.0" on Alice's machine
    And NuGet publishes "csharp-ls" at "0.29.0" at the newest
    When Alice plans
    Then the change set reports 1 change
    And the change set reports "csharp-ls" at "0.28.0" where NuGet publishes "0.29.0" at the newest

  Scenario: A .NET tool declaring no version at the newest NuGet publishes is converged, whatever tools its id is part of
    Given Alice declares the .NET tool "csharp-ls"
    And dotnet holds "csharp-ls" at "0.29.0" on Alice's machine
    And NuGet publishes "csharp-ls" at "0.29.0" at the newest
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports the machine as converged

  Scenario: A .NET tool dotnet does not hold is reported as a change
    Given Alice declares the .NET tool "csharp-ls"
    And NuGet publishes "csharp-ls" at "0.29.0" at the newest
    When Alice plans
    Then the change set reports 1 change
    And the change set mentions "csharp-ls"

  Scenario: A .NET tool declaring no version whose package NuGet does not list is blocked rather than converged
    Given Alice declares the .NET tool "csharp-ls"
    And dotnet holds "csharp-ls" at "0.29.0" on Alice's machine
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports 1 blocked resource
    And the change set does not report the machine as converged

  Scenario: A dart package dart has not installed is reported as a change
    Given Alice declares the dart package "coderabbit_findings" from "tools/coderabbit-findings" of "https://github.com/Alice/dotfiles.git" at "main"
    And the directory dart install writes to is on Alice's search path
    When Alice plans
    Then the change set reports 1 change
    And the change set mentions "coderabbit_findings"

  Scenario: A dart package installed from what its reference names is reported as converged
    Given Alice declares the dart package "coderabbit_findings" from "tools/coderabbit-findings" of "https://github.com/Alice/dotfiles.git" at "main"
    And the directory dart install writes to is on Alice's search path
    And dart holds "coderabbit_findings" as its reference names it on Alice's machine
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports the machine as converged

  Scenario: A dart package whose origin cannot be asked is blocked rather than drifted
    Given Alice declares the dart package "coderabbit_findings" from "tools/coderabbit-findings" of "https://github.com/Alice/dotfiles.git" at "main"
    And the directory dart install writes to is on Alice's search path
    And origin cannot be asked about "coderabbit_findings" from Alice's machine
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports 1 blocked resource
    And the change set reports "coderabbit_findings" as blocked because its actual state could not be read

  Scenario: A dart package is blocked while the directory dart install writes to is off the search path
    Given Alice declares the dart package "coderabbit_findings" from "tools/coderabbit-findings" of "https://github.com/Alice/dotfiles.git" at "main"
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports 1 blocked resource
    And the change set reports "coderabbit_findings" as blocked for want of dart's bin directory on the search path

  Scenario: A dart package is blocked on a machine without dart
    Given Alice declares the dart package "coderabbit_findings" from "tools/coderabbit-findings" of "https://github.com/Alice/dotfiles.git" at "main"
    And the directory dart install writes to is on Alice's search path
    And dart is absent from Alice's machine
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports 1 blocked resource

  Scenario: An application whose presence check cannot be run is blocked rather than drifted
    Given Alice declares the application "Neovim"
    And the presence check for "Neovim" cannot be run on Alice's machine
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports 1 blocked resource
    And the change set does not report the machine as converged

  Scenario: A notice is reported whether or not anything has drifted
    Given Alice declares the notice "Sync the Android Studio settings repository"
    When Alice plans
    Then the change set reports 0 changes
    And the change set mentions "Sync the Android Studio settings repository"

  Scenario: An application is reported before the symlink that writes into its directory
    Given Alice declares the symlink "vscode/settings.json" at "settings.json"
    And Alice declares the application "Visual Studio Code"
    And the dotfiles repository has been cloned on Alice's machine
    And Visual Studio Code is not installed on Alice's machine
    When Alice plans
    Then the change set lists the application before the symlink

  Scenario: Planning twice against one machine produces the same change set
    Given Alice declares the application "Neovim"
    And Alice declares the application "Discord"
    And Neovim is not installed on Alice's machine
    And Discord is not installed on Alice's machine
    When Alice plans twice
    Then both change sets are the same

  Scenario: Planning leaves the machine exactly as it was
    Given Alice declares the application "Neovim"
    And Alice declares the winget package "Microsoft.PowerShell"
    And Neovim is not installed on Alice's machine
    When Alice plans
    Then nothing on Alice's machine has changed

  Scenario: A command without a presence check is reported as changing on every run
    Given Alice declares the command "refresh-completions" with no presence check
    When Alice plans
    Then the change set reports 1 change

  Scenario: A command whose declared check already passes is reported as converged
    Given Alice declares the command "refresh-completions" checked by the output of "completions --status"
    And the check "completions --status" already passes on Alice's machine
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports the machine as converged

  Scenario: A command whose declared check does not pass yet is reported as a change
    Given Alice declares the command "refresh-completions" checked by the output of "completions --status"
    And the check "completions --status" does not pass on Alice's machine
    When Alice plans
    Then the change set reports 1 change
    And the change set mentions "refresh-completions"

  Scenario: A command whose presence check cannot be run is blocked rather than drifted
    Given Alice declares the command "refresh-completions" checked by the output of "completions --status"
    And the check "completions --status" cannot be run on Alice's machine
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports 1 blocked resource
    And the change set does not report the machine as converged

  Scenario: A command checked through WSL is blocked without it, which is what runs the check
    Given Alice declares the command "refresh-completions" checked through WSL
    And the check "completions --status" already passes through WSL on Alice's machine
    And wsl is absent from Alice's machine
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports 1 blocked resource
    And the change set does not report the machine as converged

  Scenario: A command checked through WSL is converged when WSL is there to run the check
    Given Alice declares the command "refresh-completions" checked through WSL
    And the check "completions --status" already passes through WSL on Alice's machine
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports the machine as converged

  Scenario: A command run in PowerShell is blocked without pwsh, which is what runs it
    Given Alice declares the command "refresh-completions" run in PowerShell with no presence check
    And pwsh is absent from Alice's machine
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports "refresh-completions" as blocked because pwsh is not on the path
    And the change set does not report the machine as converged

  Scenario: A command run in PowerShell is a change when pwsh is there to run it
    Given Alice declares the command "refresh-completions" run in PowerShell with no presence check
    When Alice plans
    Then the change set reports 1 change
    And the change set mentions "refresh-completions"

  Scenario: A workspace crate whose content matches the repository is converged
    Given Alice declares the cargo workspace in the dotfiles repository
    And the dotfiles repository has been cloned on Alice's machine
    And the workspace holds the crate "stop-gate"
    And cargo installed "stop-gate" from the content the workspace holds now
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports the machine as converged

  Scenario: A workspace crate whose content differs from the repository is a change
    Given Alice declares the cargo workspace in the dotfiles repository
    And the dotfiles repository has been cloned on Alice's machine
    And the workspace holds the crate "stop-gate"
    And cargo installed "stop-gate" from content the workspace has since changed
    When Alice plans
    Then the change set reports 1 change
    And the change set mentions "stop-gate"

  Scenario: A workspace crate cargo has never installed is a change
    Given Alice declares the cargo workspace in the dotfiles repository
    And the dotfiles repository has been cloned on Alice's machine
    And the workspace holds the crate "stop-gate"
    When Alice plans
    Then the change set reports 1 change
    And the change set mentions "stop-gate"

  Scenario: A workspace crate cargo records as installed is a change once its binary is gone
    Given Alice declares the cargo workspace in the dotfiles repository
    And the dotfiles repository has been cloned on Alice's machine
    And the workspace holds the crate "session-mining"
    And cargo installed "session-mining" from the content the workspace holds now
    And the binary "tool-use-statistics" of "session-mining" is gone from where cargo installs it
    When Alice plans
    Then the change set reports 1 change
    And the change set reports the binary "tool-use-statistics" of "session-mining" as absent

  Scenario: A workspace crate cargo installed from content the dotfiles repository cannot account for is a change
    Given Alice declares the cargo workspace in the dotfiles repository
    And the dotfiles repository has been cloned on Alice's machine
    And the workspace holds the crate "stop-gate"
    And cargo installed "stop-gate" from content the dotfiles repository cannot account for
    When Alice plans
    Then the change set reports 1 change
    And the change set reports 0 blocked resources
    And the change set mentions "stop-gate"

  Scenario: A workspace crate whose binary does not report the build it was made from is a change
    Given Alice declares the cargo workspace in the dotfiles repository
    And the dotfiles repository has been cloned on Alice's machine
    And the workspace holds the crate "session-mining"
    And cargo installed "session-mining" from the content the workspace holds now
    And the binary "sweep" of "session-mining" reports only the version of its package
    When Alice plans
    Then the change set reports 1 change
    And the change set reports the binary "sweep" of "session-mining" as stale

  Scenario: A workspace crate whose binary another file shadows on the search path is converged and reported
    Given Alice declares the cargo workspace in the dotfiles repository
    And the dotfiles repository has been cloned on Alice's machine
    And the workspace holds the crate "stop-gate"
    And cargo installed "stop-gate" from the content the workspace holds now
    And another "stop-gate" comes before cargo's on Alice's search path
    When Alice plans
    Then the change set reports 0 changes to the workspace's crates
    And the change set reports a finding for "stop-gate" that another "stop-gate" shadows it

  Scenario: A shadowed workspace crate whose own binary is behind the repository is still a change
    Given Alice declares the cargo workspace in the dotfiles repository
    And the dotfiles repository has been cloned on Alice's machine
    And the workspace holds the crate "stop-gate"
    And cargo installed "stop-gate" from content the workspace has since changed
    And another "stop-gate" comes before cargo's on Alice's search path
    When Alice plans
    Then the change set reports 1 change to the workspace's crates
    And the change set reports the binary "stop-gate" of "stop-gate" as shadowed

  Scenario: A binary an earlier build of the workspace left behind is planned for removal
    Given Alice declares the cargo workspace in the dotfiles repository
    And the dotfiles repository has been cloned on Alice's machine
    And the workspace holds the crate "stop-gate"
    And cargo installed "stop-gate" from the content the workspace holds now
    And an earlier build of the dotfiles workspace left the binary "session-census" behind
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports 1 binary to remove
    And the change set mentions "session-census, built from 1b9e0c1d2f3a4b5c6d7e8f90a1b2c3d4e5f60718 of Alice/dotfiles, which no member of a declared workspace declares"
    And the change set does not report the machine as converged

  Scenario: Every binary an earlier build left behind that no member declares is planned for removal
    Given Alice declares the cargo workspace in the dotfiles repository
    And the dotfiles repository has been cloned on Alice's machine
    And the workspace holds the crate "stop-gate"
    And cargo installed "stop-gate" from the content the workspace holds now
    And an earlier build of the dotfiles workspace left the binaries "sweep" and "reach" behind
    When Alice plans
    Then the change set reports 2 binaries to remove

  Scenario: A binary an earlier build left behind that a member now declares is not planned for removal
    Given Alice declares the cargo workspace in the dotfiles repository
    And the dotfiles repository has been cloned on Alice's machine
    And the workspace holds the crate "session-tools"
    And the crate "session-tools" declares the binary "sweep"
    And an earlier build of the dotfiles workspace left the binary "sweep" behind
    And cargo installed "session-tools" from the content the workspace holds now
    When Alice plans
    Then the change set reports 0 binaries to remove

  Scenario: A binary built from a commit no declared clone holds is kept and named with how to remove it
    Given Alice declares the cargo workspace in the dotfiles repository
    And the dotfiles repository has been cloned on Alice's machine
    And the workspace holds the crate "stop-gate"
    And cargo installed "stop-gate" from the content the workspace holds now
    And a build from a commit no declared clone holds left the binary "session-census" where cargo installs
    When Alice plans
    Then the change set reports 0 binaries to remove
    And the change set mentions "session-census 0123456789abcdef0123456789abcdef01234567"
    And the change set mentions "remove it with: rm"
    And the change set reports the machine as converged

  Scenario: A binary that names no commit is left alone
    Given Alice declares the cargo workspace in the dotfiles repository
    And the dotfiles repository has been cloned on Alice's machine
    And the workspace holds the crate "stop-gate"
    And cargo installed "stop-gate" from the content the workspace holds now
    And a binary "committed" that names no commit sits where cargo installs
    When Alice plans
    Then the change set reports 0 binaries to remove
    And the change set reports the machine as converged

  Scenario: A clone that cannot be opened to look up a commit leaves every binary undecided
    Given Alice declares the cargo workspace in the dotfiles repository
    And the dotfiles repository has been cloned on Alice's machine
    And the workspace holds the crate "stop-gate"
    And cargo installed "stop-gate" from the content the workspace holds now
    And an earlier build of the dotfiles workspace left the binary "session-census" behind
    And a build from a commit no declared clone holds left the binary "reach" where cargo installs
    And the clone of the dotfiles repository cannot be opened to look up a commit
    When Alice plans
    Then the change set reports 0 binaries to remove
    And the change set does not mention "reach 0123456789abcdef0123456789abcdef01234567"

  Scenario: A member cargo recorded is planned to be handed over from cargo's record
    Given Alice declares the cargo workspace in the dotfiles repository
    And the dotfiles repository has been cloned on Alice's machine
    And the workspace holds the crate "stop-gate"
    And cargo installed "stop-gate" from the content the workspace holds now
    And cargo records "stop-gate" as installed from the dotfiles repository
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports 1 binary to remove
    And the change set mentions "cargo's record of stop-gate 0.1.0 from Alice/dotfiles, keeping its binaries"
    And the change set does not report the machine as converged

  Scenario: A binary cargo records is never asked for its version, and never removed
    Given Alice declares the cargo workspace in the dotfiles repository
    And the dotfiles repository has been cloned on Alice's machine
    And the workspace holds the crate "stop-gate"
    And cargo installed "stop-gate" from the content the workspace holds now
    And cargo installed "ripgrep" from crates.io, with a binary that reports a commit of the dotfiles workspace
    When Alice plans
    Then the change set reports 0 binaries to remove
    And the binary "ripgrep" was never asked for its version

  Scenario: A workspace crate is blocked while cargo's bin directory is not on the search path
    Given Alice declares the cargo workspace in the dotfiles repository
    And the dotfiles repository has been cloned on Alice's machine
    And the workspace holds the crate "stop-gate"
    And cargo's bin directory is not on Alice's search path
    When Alice plans
    Then the change set reports 0 changes to the workspace's crates
    And the change set reports 1 blocked resource
    And the change set reports "stop-gate" as blocked for want of cargo's bin directory on the search path

  Scenario: A crate added to the workspace is planned without the configuration changing
    Given Alice declares the cargo workspace in the dotfiles repository
    And the dotfiles repository has been cloned on Alice's machine
    And the workspace holds the crate "stop-gate"
    And the workspace holds the crate "claude-statusline"
    When Alice plans
    Then the change set reports 2 changes
    And the change set mentions "claude-statusline"

  Scenario: A workspace whose repository is not cloned yet is named as uncloned
    Given Alice declares the cargo workspace in the dotfiles repository
    And the workspace holds the crate "stop-gate"
    And the dotfiles repository has not been cloned on Alice's machine
    When Alice plans
    Then the change set reports 0 changes
    And the change set names the cargo workspace in the dotfiles repository as uncloned
    And the change set does not report the machine as converged

  Scenario: A workspace crate is blocked without git, which is what fetches the repository it installs from
    Given Alice declares the cargo workspace in the dotfiles repository
    And the dotfiles repository has been cloned on Alice's machine
    And the workspace holds the crate "stop-gate"
    And git is absent from Alice's machine
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports 1 blocked resource
    And the change set does not report the machine as converged

  Scenario: A crate from the registry needs no git, since nothing is fetched to install it
    Given Alice declares the cargo package "ripgrep"
    And git is absent from Alice's machine
    When Alice plans
    Then the change set reports 1 change

  Scenario: A cargo package installed at the version declared is reported as converged
    Given Alice declares the cargo package "cargo-mutants" at "27.1.0"
    And cargo holds "cargo-mutants" at "27.1.0" on Alice's machine
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports the machine as converged

  Scenario: A cargo package installed at another version than declared is a change naming both versions
    Given Alice declares the cargo package "cargo-mutants" at "27.1.0"
    And cargo holds "cargo-mutants" at "27.0.0" on Alice's machine
    When Alice plans
    Then the change set reports 1 change
    And the change set reports "cargo-mutants" at "27.0.0" where "27.1.0" is declared

  Scenario: A cargo package declaring no version is converged at the newest version crates.io publishes
    Given Alice declares the cargo package "ripgrep"
    And cargo holds "ripgrep" at "15.1.0" on Alice's machine
    And crates.io publishes "ripgrep" at "15.1.0" at the newest
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports the machine as converged

  Scenario: A cargo package declaring no version behind the newest crates.io publishes is a change naming both versions
    Given Alice declares the cargo package "ripgrep"
    And cargo holds "ripgrep" at "14.1.1" on Alice's machine
    And crates.io publishes "ripgrep" at "15.1.0" at the newest
    When Alice plans
    Then the change set reports 1 change
    And the change set reports "ripgrep" at "14.1.1" where crates.io publishes "15.1.0" at the newest

  Scenario: A cargo package declaring no version is blocked rather than converged when crates.io cannot be asked
    Given Alice declares the cargo package "ripgrep"
    And cargo holds "ripgrep" at "15.1.0" on Alice's machine
    And crates.io refuses to list "ripgrep" to Alice's machine with status 503
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports 1 blocked resource
    And the change set does not report the machine as converged

  Scenario: A server claude does not hold is reported as a change
    Given Alice declares the claude mcp server "serena"
    When Alice plans
    Then the change set reports 1 change
    And the change set mentions "serena"

  Scenario: A server claude holds as Alice declared it is reported as converged
    Given Alice declares the claude mcp server "serena"
    And claude holds "serena" as Alice declared it on Alice's machine
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports the machine as converged

  Scenario: A server claude starts with other arguments is a change naming the ones it holds
    Given Alice declares the claude mcp server "serena"
    And claude holds "serena" started with "start-mcp-server --context ide" on Alice's machine
    When Alice plans
    Then the change set reports 1 change
    And the change set reports "serena" as registered with the arguments "start-mcp-server --context ide"

  Scenario: An environment variable the machine does not set is reported as a change
    Given Alice declares the environment variable "EDITOR" as "nvim"
    When Alice plans
    Then the change set reports 1 change
    And the change set mentions "EDITOR"

  Scenario: An environment variable already set to the declared value is reported as converged
    Given Alice declares the environment variable "EDITOR" as "nvim"
    And "EDITOR" is set to "nvim" on Alice's machine
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports the machine as converged

  Scenario: An environment variable set to something else is a change naming what it is set to
    Given Alice declares the environment variable "EDITOR" as "nvim"
    And "EDITOR" is set to "notepad" on Alice's machine
    When Alice plans
    Then the change set reports 1 change
    And the change set reports "EDITOR" as set to "notepad"

  Scenario: A directory absent from the search path is reported as a change
    Given Alice declares the search path entry "tools/bin" under her home directory
    When Alice plans
    Then the change set reports 1 change
    And the change set mentions "tools"

  Scenario: A directory already on Alice's own search path is reported as converged
    Given Alice declares the search path entry "tools/bin" under her home directory
    And "tools/bin" is already on Alice's own search path
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports the machine as converged

  Scenario: A directory the machine-wide search path carries is reported as converged
    Given Alice declares the search path entry "tools/bin" under her home directory
    And "tools/bin" is already on the machine-wide search path
    When Alice plans
    Then the change set reports 0 changes
    And the change set reports the machine as converged

  Scenario: The directory this program installs binaries into is planned without being declared
    Given nothing is on Alice's search path
    When Alice plans
    Then the change set reports 2 changes
    And the change set mentions "the directory this program installs binaries into"
    And the change set mentions "the directory this program installs its prerequisites into"

  Scenario: A link already into the checkout a relative source names is planned as converged
    Given Alice has a configuration for every machine linking ".gitconfig" to "gitconfig/.gitconfig"
    And Alice has a configuration for personal machines linking ".npmrc" to "npm/.npmrc"
    And Alice's checkout holds "gitconfig/.gitconfig"
    And Alice's checkout holds "npm/.npmrc"
    And the link ".gitconfig" already resolves to "gitconfig/.gitconfig" in Alice's checkout
    And Alice names her configurations relative to the checkout she runs in
    When Alice plans her configurations for a personal machine
    Then the link ".gitconfig" is planned as converged

  Scenario: A link already into the checkout a source names from a checkout beside it is planned as converged
    Given Alice has a configuration for every machine linking ".gitconfig" to "gitconfig/.gitconfig"
    And Alice has a configuration for personal machines linking ".npmrc" to "npm/.npmrc"
    And Alice's checkout holds "gitconfig/.gitconfig"
    And Alice's checkout holds "npm/.npmrc"
    And the link ".gitconfig" already resolves to "gitconfig/.gitconfig" in Alice's checkout
    And Alice names her configurations from another checkout beside hers
    When Alice plans her configurations for a personal machine
    Then the link ".gitconfig" is planned as converged

  Scenario: A link into another checkout is reported with where it should resolve instead
    Given Alice declares the symlink "gitconfig/.gitconfig" at ".gitconfig"
    And the link ".gitconfig" already resolves to "gitconfig/.gitconfig" in another checkout
    When Alice plans
    Then the change set reports 1 change
    And the change set names "gitconfig/.gitconfig" in the dotfiles repository as where the link should resolve

  Scenario: A plan naming no machine plans the class and the sources the last apply recorded
    Given Alice's last apply was for a work machine reading "github:Employer/dotfiles/config"
    When Alice plans naming neither a machine nor a source
    Then the plan is for a work machine reading "github:Employer/dotfiles/config"

  Scenario: A plan naming no machine on a machine no apply has recorded is refused naming the manifest
    Given Alice's machine holds no manifest
    When Alice plans naming neither a machine nor a source
    Then planning is refused
    And the refusal mentions "machine.json"

  Scenario: A plan naming no machine is refused by a manifest recording no run
    Given Alice's machine holds a manifest written before runs were recorded
    When Alice plans naming neither a machine nor a source
    Then planning is refused
    And the refusal mentions "records no run"

  Scenario: A machine named outright is planned from the default source whatever the last apply recorded
    Given Alice's last apply was for a work machine reading "github:Employer/dotfiles/config"
    When Alice plans a personal machine naming no source
    Then the plan is for a personal machine reading "github:RobinCombrink/dotfiles/config"

  Scenario: A source named beside no machine replaces the recorded sources and keeps the recorded class
    Given Alice's last apply was for a work machine reading "github:Employer/dotfiles/config"
    When Alice plans naming only the source "github:Alice/dotfiles/config"
    Then the plan is for a work machine reading "github:Alice/dotfiles/config"
