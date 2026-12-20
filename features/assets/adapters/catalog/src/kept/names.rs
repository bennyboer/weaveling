/// The text a person is searched by: name and email, in lowercase.
/// Storing it in lowercase makes search ignore case the same way on every backend.
pub(crate) fn to_person_search_text(name: &str, email: &str) -> String {
    format!("{name} {email}").to_lowercase()
}

pub(crate) fn to_project_search_text(name: &str) -> String {
    name.to_lowercase()
}

/// Turns a search term into a `LIKE` pattern that matches it anywhere, in lowercase.
/// The characters `%`, `_` and `\` in the term are escaped, so they match literally.
pub(crate) fn to_pattern(term: &str) -> String {
    let mut pattern = String::from("%");
    for sign in term.to_lowercase().chars() {
        if matches!(sign, '%' | '_' | '\\') {
            pattern.push('\\');
        }
        pattern.push(sign);
    }
    pattern.push('%');

    pattern
}
