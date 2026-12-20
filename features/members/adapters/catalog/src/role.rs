use members_core::{CatalogError, Role};

pub fn to_column(role: Role) -> &'static str {
    match role {
        Role::Owner => "owner",
        Role::Author => "author",
        Role::Reader => "reader",
    }
}

pub fn read(kept: &str) -> Result<Role, CatalogError> {
    match kept {
        "owner" => Ok(Role::Owner),
        "author" => Ok(Role::Author),
        "reader" => Ok(Role::Reader),
        other => Err(CatalogError::Backend(
            format!("role holds {other:?}, which is no role").into(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_role_reads_back_as_written() {
        // expect: each role reads back as it was written
        for role in [Role::Owner, Role::Author, Role::Reader] {
            assert_eq!(read(to_column(role)).ok(), Some(role));
        }
    }

    #[test]
    fn a_role_nobody_declared_is_no_role() {
        // expect: an undeclared role is refused
        assert!(read("editor").is_err());
    }
}
