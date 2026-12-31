use super::*;

#[test]
fn the_lane_replacing_the_running_build_is_called_self() {
    assert_eq!(Lane::Replacement.to_string(), "self");
}
