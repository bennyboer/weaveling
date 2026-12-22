use assets_core::{CatalogError, HeldMark, Holders, Sorted, Usage};

use crate::kept::{ACCOUNT, INSTANCE, PROJECT};

/// Returns the totals an asset counts in, each as a bound and whose total it is.
/// The installation's total always counts.
/// The uploader's total counts if there is an uploader.
/// The project's total counts if the asset belongs to a project.
pub(crate) fn bounds_of(
    uploader: Option<&str>,
    owner_kind: &str,
    owner: &str,
) -> Vec<(&'static str, String)> {
    let mut bounds = vec![(INSTANCE, String::new())];
    if let Some(uploader) = uploader {
        bounds.push((ACCOUNT, uploader.to_owned()));
    }
    if owner_kind == PROJECT {
        bounds.push((PROJECT, owner.to_owned()));
    }

    bounds
}

/// Builds the usage from the totals that were read, matching each total by its bound.
/// A total that was never stored counts as zero.
pub(crate) fn to_usage(
    totals: impl IntoIterator<Item = (String, i64)>,
) -> Result<Usage, CatalogError> {
    let mut usage = Usage::default();
    for (bound, total) in totals {
        let total = u64::try_from(total).map_err(CatalogError::backend)?;
        match bound.as_str() {
            INSTANCE => usage.instance = total,
            ACCOUNT => usage.account = total,
            PROJECT => usage.project = total,
            _ => {}
        }
    }

    Ok(usage)
}

/// Builds the SQL for the storage overview, using the backend's placeholder style.
///
/// The parameters are bound in this order: the bound and the page size,
/// then the cursor's total (only when sorted by use) and id, and last the search pattern.
///
/// With a search term the query starts from the names and joins their totals.
/// That way a rare term does not make the database walk every total.
pub(crate) fn holdings_query(
    placeholder: fn(usize) -> String,
    holders: Holders,
    sorted: Sorted,
    after: Option<&HeldMark>,
    matching: bool,
) -> String {
    let mut next = 2;
    let mut bound_next = || {
        next += 1;
        placeholder(next)
    };
    let (names, key, name, email) = match holders {
        Holders::Accounts => ("asset_people", "account", "named.name", "named.email"),
        Holders::Projects => (
            "asset_project_search",
            "project",
            "CAST(NULL AS TEXT)",
            "CAST(NULL AS TEXT)",
        ),
    };
    let (joined, on) = if matching {
        (
            format!("{names} named CROSS JOIN asset_usage usage"),
            format!(" AND usage.id = named.{key}"),
        )
    } else {
        (
            format!("asset_usage usage LEFT JOIN {names} named ON named.{key} = usage.id"),
            String::new(),
        )
    };
    let mut asked = format!(
        "SELECT usage.id AS id, usage.total AS total, {name} AS name, {email} AS email \
         FROM {joined} \
         WHERE usage.bound = {} AND usage.total > 0{on}",
        placeholder(1)
    );
    if after.is_some() {
        match sorted {
            Sorted::MostUsed => {
                let total = bound_next();
                let id = bound_next();
                asked.push_str(&format!(
                    " AND (usage.total < {total} OR (usage.total = {total} AND usage.id > {id}))"
                ));
            }
            Sorted::ById => asked.push_str(&format!(" AND usage.id > {}", bound_next())),
        }
    }
    if matching {
        asked.push_str(&format!(
            " AND named.searched LIKE {} ESCAPE '\\'",
            bound_next()
        ));
    }
    asked.push_str(match sorted {
        Sorted::MostUsed => " ORDER BY usage.total DESC, usage.id",
        Sorted::ById => " ORDER BY usage.id",
    });
    asked.push_str(&format!(" LIMIT {}", placeholder(2)));

    asked
}
