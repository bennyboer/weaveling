/// Values as one column, one to a line; none of them holds a line break.
pub fn to_lines<'a>(values: impl Iterator<Item = &'a str>) -> String {
    values.collect::<Vec<_>>().join("\n")
}

/// The values of a column written by `lines`, an empty one holding none.
pub fn to_values(column: &str) -> impl Iterator<Item = &str> {
    column.lines().filter(|line| !line.is_empty())
}
