use super::*;

#[test]
fn a_host_this_tool_does_not_know_is_rejected_with_the_ones_it_does() {
    let error = Host::from_str("laptop").unwrap_err();

    assert!(
        error.contains("workstation") && error.contains("cloud"),
        "{error}"
    );
}

#[test]
fn every_host_is_written_the_way_it_is_read() {
    for host in Host::iter() {
        assert_eq!(Host::from_str(&host.to_string()), Ok(host));
    }
}

#[test]
fn every_host_reaches_json_spelled_the_way_it_is_written() {
    for host in Host::iter() {
        assert_eq!(serde_json::to_string(&host).unwrap(), format!("\"{host}\""));
    }
}
