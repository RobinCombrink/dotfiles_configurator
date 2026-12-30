use std::str::FromStr;

use super::*;

#[test]
fn a_host_this_tool_does_not_know_is_rejected_with_the_ones_it_does() {
    let error = Host::from_str("laptop").unwrap_err().to_string();

    assert!(
        error.contains("workstation") && error.contains("cloud"),
        "{error}"
    );
}

#[test]
fn every_host_is_written_the_way_it_is_read() {
    for host in Host::VARIANTS {
        assert_eq!(Host::from_str(&host.to_string()), Ok(*host));
    }
}
