use super::*;

fn read(table: &str) -> Result<MemberHosts, String> {
    toml::from_str::<MemberMetadata>(table)
        .map(|metadata| metadata.dotfiles_configurator.hosts)
        .map_err(|refusal| refusal.to_string())
}

fn included(hosts: &MemberHosts) -> [bool; 2] {
    [Host::Workstation, Host::Cloud].map(|host| hosts.includes(host))
}

#[test]
fn a_members_hosts_are_the_ones_its_manifest_lists() {
    let listing = |hosts: &str| {
        included(
            &read(&format!("[dotfiles-configurator]\nhosts = {hosts}\n")).expect("a list of hosts"),
        )
    };

    assert_eq!(
        [
            listing(r#"["workstation"]"#),
            listing(r#"["cloud"]"#),
            listing(r#"["cloud", "workstation"]"#),
        ],
        [[true, false], [false, true], [true, true]]
    );
}

#[test]
fn a_member_whose_manifest_lists_no_hosts_is_of_every_host() {
    for table in ["", "[dotfiles-configurator]\n", "[docs.rs]\nhosts = 7\n"] {
        let hosts = read(table).expect("a manifest listing no hosts");

        assert_eq!(
            (&hosts, included(&hosts)),
            (&MemberHosts::Every, [true, true]),
            "{table:?}"
        );
    }
}

#[test]
fn a_table_that_lists_no_known_host_or_holds_another_key_is_refused_naming_what_is_wrong() {
    for (held, named) in [
        (r#"hosts = ["workstation", "mainframe"]"#, "mainframe"),
        ("hosts = []", "lists no host"),
        (r#"host = ["cloud"]"#, "`host`"),
    ] {
        let refusal =
            read(&format!("[dotfiles-configurator]\n{held}\n")).expect_err("a refused table");

        assert!(refusal.contains(named), "{held}: {refusal}");
    }
}
