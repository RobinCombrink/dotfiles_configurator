#![allow(clippy::disallowed_macros)]

#[path = "../common/declarations.rs"]
mod declarations;
#[path = "../common/fake_machine.rs"]
mod fake_machine;

mod apply_lock;
mod applying;
mod build_stage;
#[cfg(target_family = "windows")]
mod cargo_binaries_first;
mod change_set;
mod clone_fetching;
mod closing_notices;
mod confirming;
mod dangling_links;
mod dart_installation;
mod dart_mirrors;
mod declared_clone;
mod directory_links;
mod elevating;
mod fetched_workspaces;
mod flutter_sdk;
mod fresh_clone;
mod installer_download;
mod lanes;
mod machine_manifest;
mod member_build;
mod migration;
mod pinned_source;
mod planned_run;
mod planning;
mod prerequisites;
mod process;
mod process_of_its_own;
mod reading;
mod real_cargo;
mod reporting;
mod schema;
mod undecided_removals;
mod workspace_repository;
mod workspace_sources;
