/// The address all assets are asked for under.
pub(super) const ASSETS: &str = "/api/assets";

/// The subject an answer about assets is read as.
pub(super) const ASSET: &str = "asset";

/// Builds an address from a path and what it asks, leaving out what is not asked and encoding every value.
pub(super) fn addressed(path: &str, asked: &[(&str, Option<String>)]) -> String {
    let asked: Vec<String> = asked
        .iter()
        .filter_map(|(name, value)| {
            value
                .as_deref()
                .map(|value| format!("{name}={}", encoded(value)))
        })
        .collect();

    match asked.is_empty() {
        true => path.to_owned(),
        false => format!("{path}?{}", asked.join("&")),
    }
}

/// Percent-encodes a term for an address, keeping only letters, digits and `-_.~` as they are.
pub(super) fn encoded(term: &str) -> String {
    term.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                char::from(byte).to_string()
            }
            other => format!("%{other:02X}"),
        })
        .collect()
}
