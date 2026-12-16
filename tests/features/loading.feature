Feature: Loading a configuration

  Several configurations are read together and merged into the one desired state a machine is
  converged against. Each configuration declares which machines it is for, and an invocation names
  which class of machine it is running on, so where configurations are read from cannot change which
  of them apply. A run reads one configuration for every machine and exactly one for this class, and
  a configuration the tool cannot honour is refused before anything is read from the machine.

  Scenario: A configuration for another class of machine is left out
    Given Alice has a configuration for every machine linking ".gitconfig" to "gitconfig/.gitconfig"
    And Alice has a configuration for personal machines linking ".npmrc" to "npm/.npmrc"
    And Alice's employer's repository has a configuration for work machines linking ".yarnrc" to "yarn/.yarnrc"
    When Alice loads her configurations for a personal machine
    Then the desired state links ".npmrc"
    And the desired state does not link ".yarnrc"

  Scenario: A configuration for every machine applies alongside the machine's own
    Given Alice has a configuration for every machine linking ".gitconfig" to "gitconfig/.gitconfig"
    And Alice has a configuration for personal machines linking ".npmrc" to "npm/.npmrc"
    When Alice loads her configurations for a personal machine
    Then the desired state links ".gitconfig"
    And the desired state links ".npmrc"

  Scenario: A machine nothing applies to is refused rather than converged against nothing
    Given Alice has a configuration for work machines linking ".npmrc" to "npm/.npmrc"
    When Alice loads her configurations for a personal machine
    Then loading is refused
    And the refusal mentions "personal"

  Scenario: A set holding nothing for this machine's class is refused
    Given Alice has a configuration for every machine linking ".gitconfig" to "gitconfig/.gitconfig"
    When Alice loads her configurations for a personal machine
    Then loading is refused
    And the refusal mentions "machine's class"

  Scenario: A set holding nothing for every machine is refused
    Given Alice has a configuration for personal machines linking ".npmrc" to "npm/.npmrc"
    When Alice loads her configurations for a personal machine
    Then loading is refused
    And the refusal mentions "every machine"

  Scenario: A source whose configurations belong in two trees is refused
    Given Alice has a configuration for every machine linking ".gitconfig" to "gitconfig/.gitconfig"
    And Alice has a configuration for work machines linking ".npmrc" to "npm/.npmrc"
    When Alice loads her configurations for a personal machine
    Then loading is refused
    And the refusal mentions "two trees"
    And the refusal mentions "and one for machines of class work, which clones under Work"

  Scenario: A file that is not a configuration is left where it lies
    Given Alice has a configuration for every machine linking ".gitconfig" to "gitconfig/.gitconfig"
    And Alice has a configuration for personal machines linking ".npmrc" to "npm/.npmrc"
    And Alice keeps a "README.md" alongside her configurations
    When Alice loads her configurations for a personal machine
    Then the desired state links ".gitconfig"

  Scenario: A configuration for another machine is refused when it cannot be read
    Given Alice has a configuration for every machine linking ".gitconfig" to "gitconfig/.gitconfig"
    And Alice has a configuration for work machines declaring version "0.1.0"
    When Alice loads her configurations for a personal machine
    Then loading is refused
    And the refusal mentions "0.1.0"

  Scenario: A configuration whose version is not a generation is refused by version
    Given Alice has a configuration declaring version "0.1.0"
    When Alice loads her configurations for a personal machine
    Then loading is refused
    And the refusal mentions "0.1.0"
    And the refusal mentions the generation this build is

  Scenario: A configuration stating the generation below this build is read
    Given Alice has a configuration for every machine declaring the generation below this build linking ".gitconfig" to "gitconfig/.gitconfig"
    And Alice has a configuration for personal machines linking ".npmrc" to "npm/.npmrc"
    When Alice loads her configurations for a personal machine
    Then the desired state links ".gitconfig"

  Scenario: A configuration a generation back is rewritten rather than refused
    Given Alice has a configuration for every machine declaring the generation below this build linking ".gitconfig" to "gitconfig/.gitconfig"
    And Alice has a configuration for personal machines linking ".npmrc" to "npm/.npmrc"
    When Alice loads her configurations for a personal machine
    Then 1 configuration is waiting to be rewritten

  Scenario: A configuration already at this generation is rewritten by nothing
    Given Alice has a configuration for every machine linking ".gitconfig" to "gitconfig/.gitconfig"
    And Alice has a configuration for personal machines linking ".npmrc" to "npm/.npmrc"
    When Alice loads her configurations for a personal machine
    Then 0 configurations are waiting to be rewritten

  Scenario: A configuration further back than one generation is refused as outgrown
    Given Alice has a configuration declaring a generation this build has outgrown
    When Alice loads her configurations for a personal machine
    Then loading is refused
    And the refusal mentions "intervening build"

  Scenario: A configuration needing a newer build names the generation it needs
    Given Alice has a configuration declaring a generation beyond this build
    When Alice loads her configurations for a personal machine
    Then loading is refused
    And the refusal mentions the generation the configuration needs
    And the refusal mentions the generation this build is

  Scenario: Two configurations claiming the same link differently are refused
    Given Alice has a configuration for every machine linking ".gitconfig" to "gitconfig/.gitconfig"
    And Alice has a configuration for personal machines linking ".gitconfig" to "elsewhere/.gitconfig"
    When Alice loads her configurations for a personal machine
    Then loading is refused
    And the refusal mentions "conflicting claims"

  Scenario: Two configurations spelling the same link differently are refused
    Given Alice has a configuration for every machine linking ".gitconfig" to "gitconfig/.gitconfig"
    And Alice has a configuration for personal machines linking ".GITCONFIG" to "gitconfig/.gitconfig"
    When Alice loads her configurations for a personal machine
    Then loading is refused
    And the refusal mentions "conflicting claims"

  Scenario: A run reports every configuration it could not read
    Given Alice has a configuration declaring version "0.1.0"
    And Alice has a configuration declaring version "0.2.0"
    When Alice loads her configurations for a personal machine
    Then loading is refused
    And the refusal mentions "0.1.0"
    And the refusal mentions "0.2.0"

  Scenario: A configuration Alice can read is refused alongside one she cannot
    Given Alice has a configuration for every machine linking ".gitconfig" to "gitconfig/.gitconfig"
    And Alice has a configuration declaring version "0.1.0"
    When Alice loads her configurations for a personal machine
    Then loading is refused
    And no desired state is loaded

  Scenario: A refusal names the setting at fault, not only the configuration
    Given Alice has a configuration naming no account to act as
    When Alice loads her configurations for a personal machine
    Then loading is refused
    And the refusal mentions "github_account"

  Scenario: A configuration declaring no machines it is for is refused
    Given Alice has a configuration that declares no machines it is for
    When Alice loads her configurations for a personal machine
    Then loading is refused
    And the refusal mentions "applies_to"

  Scenario: Two configurations claiming the same link identically are one resource
    Given Alice has a configuration for every machine linking ".gitconfig" to "gitconfig/.gitconfig"
    And Alice has a configuration for personal machines linking ".gitconfig" to "gitconfig/.gitconfig"
    When Alice loads her configurations for a personal machine
    Then the desired state holds 1 symlink

  Scenario: A directory inside no checkout has nothing to read a configuration's files out of
    Given Alice has a configuration for every machine linking ".gitconfig" to "gitconfig/.gitconfig"
    And Alice keeps her configurations outside any checkout
    When Alice loads her configurations for a personal machine
    Then loading is refused
    And the refusal mentions "no checkout"
    And the refusal mentions "a configuration's files out of"

  Scenario: A variable claiming the search path is refused, naming the shape that owns it
    Given Alice has a configuration declaring a variable named "Path"
    And Alice has a configuration for personal machines linking ".npmrc" to "npm/.npmrc"
    When Alice loads her configurations for a personal machine
    Then loading is refused
    And the refusal mentions "search path entry"

  Scenario: A cargo package pinned to a requirement rather than one version is refused
    Given Alice has a configuration declaring the cargo package "cargo-mutants" at "^27"
    And Alice has a configuration for personal machines linking ".npmrc" to "npm/.npmrc"
    When Alice loads her configurations for a personal machine
    Then loading is refused
    And the refusal mentions "^27"

  Scenario: A .NET tool pinned to a version that does not parse is refused
    Given Alice has a configuration declaring the .NET tool "dotnet-stryker" at "5.0"
    And Alice has a configuration for personal machines linking ".npmrc" to "npm/.npmrc"
    When Alice loads her configurations for a personal machine
    Then loading is refused
    And the refusal mentions "5.0"

  Scenario: An estate's owners are the keys of the owners object in its estate file
    Given Alice has a configuration for every machine declaring the estate "personal"
    And the estate "personal" keys the owners "Alice, Bob"
    And Alice has a configuration for personal machines linking ".npmrc" to "npm/.npmrc"
    When Alice loads her configurations for a personal machine
    Then the machine's manifest places "Alice" in the estate "personal"
    And the machine's manifest places "Bob" in the estate "personal"

  Scenario: An estate file's fields and values other than its owners' keys are not read
    Given Alice has a configuration for every machine declaring the estate "personal"
    And the estate "personal" is written as '{ "$schema": "./estate.schema.json", "owners": { "Alice": { "labels": 7 } }, "tracker": null }'
    And Alice has a configuration for personal machines linking ".npmrc" to "npm/.npmrc"
    When Alice loads her configurations for a personal machine
    Then the machine's manifest places "Alice" in the estate "personal"

  Scenario: The owner of a workspace a configuration builds is keyed by its estate file
    Given Alice has a configuration for every machine declaring the estate "personal" and building the workspace "AliceTools/tools"
    And the estate "personal" keys the owners "Alice, AliceTools"
    And Alice has a configuration for personal machines linking ".npmrc" to "npm/.npmrc"
    When Alice loads her configurations for a personal machine
    Then the machine's manifest places "AliceTools" in the estate "personal"

  Scenario: A workspace owner its estate file does not key is refused
    Given Alice has a configuration for every machine declaring the estate "personal" and building the workspace "AliceTools/tools"
    And the estate "personal" keys the owners "Alice"
    And Alice has a configuration for personal machines linking ".npmrc" to "npm/.npmrc"
    When Alice loads her configurations for a personal machine
    Then loading is refused
    And the refusal mentions "AliceTools"
    And the refusal mentions "estate.json"

  Scenario: An account its estate file does not key is refused
    Given Alice has a configuration for every machine declaring the estate "personal"
    And the estate "personal" keys the owners "Bob"
    And Alice has a configuration for personal machines linking ".npmrc" to "npm/.npmrc"
    When Alice loads her configurations for a personal machine
    Then loading is refused
    And the refusal mentions "00.dotconfig.json"
    And the refusal mentions "estate.json"

  Scenario: An estate whose folder holds no estate file is refused naming the file
    Given Alice has a configuration for every machine declaring the estate "personal"
    And the estate "personal" has a folder holding no estate file
    And Alice has a configuration for personal machines linking ".npmrc" to "npm/.npmrc"
    When Alice loads her configurations for a personal machine
    Then loading is refused
    And the refusal mentions "estate.json"

  Scenario: An estate whose folder is absent is refused naming the file
    Given Alice has a configuration for every machine declaring the estate "personal"
    And Alice has a configuration for personal machines linking ".npmrc" to "npm/.npmrc"
    When Alice loads her configurations for a personal machine
    Then loading is refused
    And the refusal mentions "estate.json"

  Scenario: An estate file holding no owners object is refused naming the file
    Given Alice has a configuration for every machine declaring the estate "personal"
    And the estate "personal" is written as '{ "labels": {} }'
    And Alice has a configuration for personal machines linking ".npmrc" to "npm/.npmrc"
    When Alice loads her configurations for a personal machine
    Then loading is refused
    And the refusal mentions "estate.json"

  Scenario: An estate file keying something GitHub would not name as an owner is refused
    Given Alice has a configuration for every machine declaring the estate "personal"
    And the estate "personal" is written as '{ "owners": { "Alice": {}, "Not An Owner": {} } }'
    And Alice has a configuration for personal machines linking ".npmrc" to "npm/.npmrc"
    When Alice loads her configurations for a personal machine
    Then loading is refused
    And the refusal mentions "Not An Owner"

  Scenario: The owner of a repository a configuration only clones is in no estate
    Given Alice has a configuration for every machine declaring the estate "personal" and cloning "flutter/flutter"
    And the estate "personal" keys the owners "Alice"
    And Alice has a configuration for personal machines linking ".npmrc" to "npm/.npmrc"
    When Alice loads her configurations for a personal machine
    Then the machine's manifest places "flutter" in no estate

  Scenario: Configurations declaring no estate place no owner in any
    Given Alice has a configuration for every machine linking ".gitconfig" to "gitconfig/.gitconfig"
    And Alice has a configuration for personal machines linking ".npmrc" to "npm/.npmrc"
    When Alice loads her configurations for a personal machine
    Then the machine's manifest names no estate

  Scenario: The manifest records the class of machine and the sources the run was given
    Given Alice has a configuration for every machine linking ".gitconfig" to "gitconfig/.gitconfig"
    And Alice has a configuration for personal machines linking ".npmrc" to "npm/.npmrc"
    When Alice loads her configurations for a personal machine
    Then the machine's manifest records a personal machine reading the sources Alice named

  Scenario: Two configurations declaring one estate are refused
    Given Alice has a configuration for every machine declaring the estate "personal"
    And Alice has a configuration for personal machines declaring the estate "personal"
    And the estate "personal" keys the owners "Alice"
    When Alice loads her configurations for a personal machine
    Then loading is refused
    And the refusal mentions "declared by both"

  Scenario: One owner in two estates is refused, however it is capitalised
    Given Alice has a configuration for every machine declaring the estate "personal"
    And the estate "personal" keys the owners "Alice"
    And Alice has a configuration for personal machines acting as "AliceHobbies", declaring the estate "hobby"
    And the estate "hobby" keys the owners "AliceHobbies, alice"
    When Alice loads her configurations for a personal machine
    Then loading is refused
    And the refusal mentions "one estate"

  Scenario: Two estates with no owner in common are both placed
    Given Alice has a configuration for every machine declaring the estate "personal"
    And the estate "personal" keys the owners "Alice"
    And Alice has a configuration for personal machines acting as "AliceHobbies", declaring the estate "hobby"
    And the estate "hobby" keys the owners "AliceHobbies, Bob"
    When Alice loads her configurations for a personal machine
    Then the machine's manifest places "Alice" in the estate "personal"
    And the machine's manifest places "Bob" in the estate "hobby"

  Scenario: Each estate acts as the account its configuration acts as
    Given Alice has a configuration for every machine declaring the estate "personal"
    And the estate "personal" keys the owners "Alice"
    And Alice has a configuration for personal machines acting as "AliceHobbies", declaring the estate "hobby"
    And the estate "hobby" keys the owners "AliceHobbies, Bob"
    When Alice loads her configurations for a personal machine
    Then the machine's manifest answers for "Alice" as the account "Alice"
    And the machine's manifest answers for "Bob" as the account "AliceHobbies"

  Scenario: An estate whose name cannot be a directory's is refused
    Given Alice has a configuration for every machine declaring the estate "../personal"
    And Alice has a configuration for personal machines linking ".npmrc" to "npm/.npmrc"
    When Alice loads her configurations for a personal machine
    Then loading is refused
    And the refusal mentions "../personal"

  Scenario Outline: The configuration declaring how many slots a bank holds sets it in the machine's manifest
    Given Alice has a configuration for every machine linking ".gitconfig" to "gitconfig/.gitconfig"
    And Alice has a configuration for personal machines giving each bank <slots> slots
    When Alice loads her configurations for a personal machine
    Then the machine's manifest gives each bank <slots> slots

    Examples:
      | slots |
      | 2     |
      | 3     |

  Scenario: Configurations declaring no slots per bank leave the manifest naming none
    Given Alice has a configuration for every machine linking ".gitconfig" to "gitconfig/.gitconfig"
    And Alice has a configuration for personal machines linking ".npmrc" to "npm/.npmrc"
    When Alice loads her configurations for a personal machine
    Then the machine's manifest names no slots per bank

  Scenario: Two configurations declaring how many slots a bank holds are refused
    Given Alice has a configuration for every machine giving each bank 2 slots
    And Alice has a configuration for personal machines giving each bank 2 slots
    When Alice loads her configurations for a personal machine
    Then loading is refused
    And the refusal mentions "slots per bank"

  Scenario: A bank given a number of slots other than two or three is refused
    Given Alice has a configuration for every machine linking ".gitconfig" to "gitconfig/.gitconfig"
    And Alice has a configuration for personal machines giving each bank 4 slots
    When Alice loads her configurations for a personal machine
    Then loading is refused
    And the refusal mentions "two or three"

  Scenario: A symlink sourced in a repository its configuration declares is read
    Given Alice has a configuration for every machine linking ".gitconfig" to "gitconfig/.gitconfig"
    And Alice has a configuration for personal machines declaring "Alice/notes" and linking ".claude/skills/common" to "plugins/common" in it
    When Alice loads her configurations for a personal machine
    Then the desired state links ".claude/skills/common"

  Scenario: A symlink sourced in a repository its configuration does not declare is refused
    Given Alice has a configuration for every machine linking ".gitconfig" to "gitconfig/.gitconfig"
    And Alice has a configuration for personal machines linking ".claude/skills/common" to "plugins/common" in "Alice/notes", which it does not declare
    When Alice loads her configurations for a personal machine
    Then loading is refused
    And the refusal mentions "Alice/notes, which the configuration does not declare"

  Scenario Outline: A symlink's path outside its repository is refused when the configuration is read
    Given Alice has a configuration for every machine linking ".gitconfig" to "gitconfig/.gitconfig"
    And Alice has a configuration for personal machines declaring "Alice/notes" and linking ".claude/skills/common" to "<path>" in it
    When Alice loads her configurations for a personal machine
    Then loading is refused
    And the refusal mentions "<refusal>"

    Examples:
      | path              | refusal            |
      | /plugins/common   | is rooted          |
      | plugins/../../etc | climbs out through |
