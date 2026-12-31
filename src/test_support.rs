use {
    crate::desired_state::{DesiredState, ResolvedResource},
    std::path::Path,
};

pub(crate) const HOME_DIRECTORY: &str = "/home/Alice";

pub(crate) fn other_than_what_every_change_set_carries(
    desired_state: &DesiredState,
) -> Vec<&ResolvedResource> {
    desired_state
        .resources
        .iter()
        .filter(|resource| {
            resource
                .identity(Path::new(HOME_DIRECTORY))
                .is_none_or(|identity| !desired_state.undeclared.contains(&identity))
        })
        .collect()
}

pub(crate) fn content_github_could_send(
    path: &str,
    kind: &str,
    encoded: Option<&str>,
) -> serde_json::Value {
    let name = path.rsplit('/').next().unwrap_or(path);
    let mut document = serde_json::json!({
        "name": name,
        "path": path,
        "sha": "8d3dfe1",
        "size": 7,
        "url": "https://api.github.invalid/contents",
        "type": kind,
        "_links": { "self": "https://api.github.invalid/contents" }
    });
    if let Some(encoded) = encoded {
        document["content"] = serde_json::Value::String(encoded.to_owned());
    }
    document
}
