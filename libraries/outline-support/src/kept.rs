use serde::{Deserialize, Serialize};

use crate::{OutlinedSection, OutlinesError};

/// A section as the table keeps it, as JSON.
#[derive(Debug, Serialize, Deserialize)]
struct KeptSection {
    section: String,
    depth: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    scenes: Vec<String>,
}

/// The sections as the table keeps them.
pub(crate) fn to_column(sections: &[OutlinedSection]) -> String {
    let kept: Vec<KeptSection> = sections
        .iter()
        .map(|outlined| KeptSection {
            section: outlined.section.clone(),
            depth: outlined.depth,
            title: outlined.title.clone(),
            scenes: outlined.scenes.clone(),
        })
        .collect();

    serde_json::to_string(&kept).expect("sections are plain data and cannot fail to serialize")
}

/// The sections the table keeps, read back.
pub(crate) fn read(kept: &str) -> Result<Vec<OutlinedSection>, OutlinesError> {
    let kept: Vec<KeptSection> = serde_json::from_str(kept).map_err(OutlinesError::backend)?;

    Ok(kept
        .into_iter()
        .map(|kept| OutlinedSection {
            section: kept.section,
            depth: kept.depth,
            title: kept.title,
            scenes: kept.scenes,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_come_back_as_they_were_kept_with_a_title_or_without() {
        // given: a nested section with a title and scenes, and one without either
        let sections = vec![
            OutlinedSection {
                section: "section_market".to_owned(),
                depth: 1,
                title: Some("The market".to_owned()),
                scenes: vec!["scene_stalls".to_owned(), "scene_fish".to_owned()],
            },
            OutlinedSection {
                section: "section_evening".to_owned(),
                depth: 0,
                title: None,
                scenes: vec![],
            },
        ];

        // when: they are written as kept and read back
        let read = crate::kept::read(&crate::kept::to_column(&sections))
            .expect("what was written reads back");

        // then: they are as they were
        assert_eq!(read, sections);
    }
}
