use std::collections::HashMap;
use std::str::FromStr;

use async_trait::async_trait;
use eventsourcing::Agent;
use feedback_core::{
    Asked, CatalogError, CataloguedFeedback, Counted, FeedbackCatalog, FeedbackId, Order, Page,
    Pending, Places, ProjectLink, Status, Subject,
};
use sqlx::query::Query;
use sqlx::sqlite::{SqliteArguments, SqliteRow};
use sqlx::{AssertSqlSafe, Row, Sqlite, SqlitePool};
use transacting::Transaction;
use transacting::sqlite;

use crate::kept;

const COLUMNS: &str =
    "feedback, project, about, comment, written_by, written_at, submitted_at, edited, done, kind";

const KEEP: &str = "
    INSERT INTO feedback (feedback, project, subject_kind, subject_id, place_kind, place_id, about,
                          comment, written_by, written_at, submitted_at, edited, done, kind)
    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
    ON CONFLICT (feedback) DO UPDATE
    SET project = excluded.project, subject_kind = excluded.subject_kind,
        subject_id = excluded.subject_id, place_kind = excluded.place_kind,
        place_id = excluded.place_id, about = excluded.about, comment = excluded.comment,
        written_by = excluded.written_by, written_at = excluded.written_at,
        submitted_at = excluded.submitted_at, edited = excluded.edited, done = excluded.done,
        kind = excluded.kind
";

/// Who wrote a piece as it was kept before, so the givers they were among are found again as it changes hands.
const WRITTEN_BY: &str = "SELECT written_by FROM feedback WHERE feedback = ?1";

const FORGET: &str = "DELETE FROM feedback WHERE feedback = ?1 RETURNING project, written_by, subject_kind, subject_id";

/// Which pieces are asked for, as the first five parameters name them, each list as JSON:
/// the project; the subjects as `[kind, id]`, none if not asked by; the places likewise; the givers;
/// and the kinds held besides, whoever left them, where only some givers are asked for.
/// With no subjects named it is feedback on the work alone, as replies are asked for by the piece they are given on.
const ASKED: &str = "
    (?1 IS NULL OR project = ?1)
    AND ((?2 IS NULL AND subject_kind <> 'feedback') OR (subject_kind, subject_id) IN (
        SELECT json_extract(value, '$[0]'), json_extract(value, '$[1]') FROM json_each(?2)))
    AND (?3 IS NULL OR (place_kind, place_id) IN (
        SELECT json_extract(value, '$[0]'), json_extract(value, '$[1]') FROM json_each(?3)))
    AND (?4 IS NULL OR written_by IN (SELECT value FROM json_each(?4)) OR kind IN (SELECT value FROM json_each(?5)))
";

const GIVERS_IN: &str =
    "SELECT giver FROM givers WHERE project = ?1 ORDER BY submitted_at, written_at, feedback";

/// Whoever gave on the subject, and whoever replied to what was given there, each part found by its subject.
const GIVERS_ON: &str = "
    SELECT written_by FROM feedback
    WHERE subject_kind = ?1 AND subject_id = ?2
      AND submitted_at IS NOT NULL AND comment IS NOT NULL
    UNION
    SELECT reply.written_by FROM feedback AS given
    JOIN feedback AS reply ON reply.subject_kind = 'feedback' AND reply.subject_id = given.feedback
    WHERE given.subject_kind = ?1 AND given.subject_id = ?2
      AND reply.submitted_at IS NOT NULL AND reply.comment IS NOT NULL
";

/// A giver's row made again from their first piece submitted in the project, or gone with the last of them.
const FORGET_GIVER: &str = "DELETE FROM givers WHERE project = ?1 AND giver = ?2";

const FIND_GIVER: &str = "
    INSERT INTO givers (project, giver, submitted_at, written_at, feedback)
    SELECT project, written_by, submitted_at, written_at, feedback
    FROM feedback
    WHERE project = ?1 AND written_by = ?2 AND submitted_at IS NOT NULL
      AND subject_kind <> 'feedback' AND comment IS NOT NULL
    ORDER BY submitted_at, written_at, feedback
    LIMIT 1
";

const DRAFTS_ON: &str = "SELECT feedback FROM feedback WHERE subject_kind = ?1 AND subject_id = ?2 AND submitted_at IS NULL AND (?3 IS NULL OR feedback > ?3) ORDER BY feedback LIMIT ?4";

const GIVEN_BY: &str = "SELECT feedback FROM feedback WHERE written_by = ?1 AND submitted_at IS NOT NULL AND (?2 IS NULL OR feedback > ?2) ORDER BY feedback LIMIT ?3";

const PIECES_ON: &str = "SELECT feedback FROM feedback WHERE subject_kind = ?1 AND subject_id = ?2 AND (?3 IS NULL OR feedback > ?3) ORDER BY feedback LIMIT ?4";

const COUNTED_ON: &str = "
    SELECT subject_kind, subject_id,
           COUNT(*) FILTER (WHERE submitted_at IS NOT NULL) AS submitted,
           COUNT(*) FILTER (WHERE submitted_at IS NOT NULL AND NOT done AND kind = 'comment') AS not_done,
           COUNT(*) FILTER (WHERE submitted_at IS NULL AND written_by = ?2) AS your_drafts
    FROM feedback
    WHERE (subject_kind, subject_id) IN (
        SELECT json_extract(value, '$[0]'), json_extract(value, '$[1]') FROM json_each(?1))
    GROUP BY subject_kind, subject_id
";

/// Keeps a giver's row as their pieces in the project now stand, in the transaction that changed them.
async fn giver_found_again(
    transaction: &mut Transaction,
    project: &str,
    giver: &str,
) -> Result<(), CatalogError> {
    for refreshing in [FORGET_GIVER, FIND_GIVER] {
        sqlx::query(refreshing)
            .bind(project)
            .bind(giver)
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
    }

    Ok(())
}

pub struct SqliteFeedbackCatalog {
    pool: SqlitePool,
}

impl SqliteFeedbackCatalog {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

fn as_json<T: serde::Serialize>(listed: &T) -> String {
    serde_json::to_string(listed).expect("what is asked for is plain data")
}

/// A query with the pieces asked for bound as its first five parameters.
/// The SQL is built only from this module's constants, so it holds nothing anyone asked with.
fn asking(sql: String, asked: &Asked) -> Query<'static, Sqlite, SqliteArguments> {
    let subjects = asked.subjects.as_ref().map(|subjects| {
        as_json(
            &subjects
                .iter()
                .map(kept::subjects::to_columns)
                .map(|(kind, id)| [kind, id])
                .collect::<Vec<[String; 2]>>(),
        )
    });
    let places = asked.places.as_ref().map(|places| match places {
        Places::Text { scenes, sections } => as_json(
            &scenes
                .iter()
                .map(|scene| ["scene".to_owned(), scene.to_string()])
                .chain(
                    sections
                        .iter()
                        .map(|section| ["section".to_owned(), section.to_string()]),
                )
                .collect::<Vec<[String; 2]>>(),
        ),
    });
    let givers = asked.given_by.as_ref().map(|givers| {
        as_json(
            &givers
                .iter()
                .map(kept::writers::to_column)
                .collect::<Vec<String>>(),
        )
    });

    sqlx::query(AssertSqlSafe(sql))
        .bind(asked.project.clone())
        .bind(subjects)
        .bind(places)
        .bind(givers)
        .bind(as_json(
            &asked
                .kinds_from_anyone
                .iter()
                .map(|kind| kept::feedback::to_kind_column(*kind))
                .collect::<Vec<&str>>(),
        ))
}

fn to_catalogued_feedback(row: &SqliteRow) -> Result<CataloguedFeedback, CatalogError> {
    let id: String = row.try_get("feedback").map_err(CatalogError::backend)?;
    let project: String = row.try_get("project").map_err(CatalogError::backend)?;
    let about: String = row.try_get("about").map_err(CatalogError::backend)?;
    let kind: String = row.try_get("kind").map_err(CatalogError::backend)?;
    let comment: Option<String> = row.try_get("comment").map_err(CatalogError::backend)?;
    let written_by: String = row.try_get("written_by").map_err(CatalogError::backend)?;
    let written_at: i64 = row.try_get("written_at").map_err(CatalogError::backend)?;
    let submitted_at: Option<i64> = row.try_get("submitted_at").map_err(CatalogError::backend)?;

    Ok(CataloguedFeedback {
        id: FeedbackId::from_str(&id).map_err(CatalogError::backend)?,
        project: ProjectLink::from(project),
        about: kept::feedback::to_about(&about)?,
        kind: kept::feedback::to_kind(&kind)?,
        comment: comment
            .as_deref()
            .map(kept::feedback::to_comment)
            .transpose()?,
        written_by: kept::writers::read(&written_by)?,
        written_at: kept::moments::read(written_at)?,
        submitted_at: submitted_at.map(kept::moments::read).transpose()?,
        edited: row.try_get("edited").map_err(CatalogError::backend)?,
        done: row.try_get("done").map_err(CatalogError::backend)?,
    })
}

fn to_all_catalogued_feedback(rows: &[SqliteRow]) -> Result<Vec<CataloguedFeedback>, CatalogError> {
    rows.iter().map(to_catalogued_feedback).collect()
}

#[async_trait]
impl FeedbackCatalog for SqliteFeedbackCatalog {
    async fn keep(
        &self,
        transaction: &mut Transaction,
        piece: &CataloguedFeedback,
    ) -> Result<(), CatalogError> {
        let (subject_kind, subject_id) = kept::subjects::to_columns(&piece.about.subject());
        let (place_kind, place_id) = kept::feedback::to_place_columns(&piece.about);
        let written_by = kept::writers::to_column(&piece.written_by);
        let written_before: Option<String> = sqlx::query_scalar(WRITTEN_BY)
            .bind(piece.id.to_string())
            .fetch_optional(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        sqlx::query(KEEP)
            .bind(piece.id.to_string())
            .bind(piece.project.as_str())
            .bind(subject_kind)
            .bind(subject_id)
            .bind(place_kind)
            .bind(place_id)
            .bind(kept::feedback::to_about_column(&piece.about))
            .bind(
                piece
                    .comment
                    .as_ref()
                    .map(kept::feedback::to_comment_column),
            )
            .bind(&written_by)
            .bind(kept::moments::to_column(piece.written_at))
            .bind(piece.submitted_at.map(kept::moments::to_column))
            .bind(piece.edited)
            .bind(piece.done)
            .bind(kept::feedback::to_kind_column(piece.kind))
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        giver_found_again(transaction, piece.project.as_str(), &written_by).await?;
        if let Some(before) = written_before
            && before != written_by
        {
            giver_found_again(transaction, piece.project.as_str(), &before).await?;
        }

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        piece: &FeedbackId,
    ) -> Result<Option<Subject>, CatalogError> {
        let forgotten = sqlx::query(FORGET)
            .bind(piece.to_string())
            .fetch_optional(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
        let Some(forgotten) = forgotten else {
            return Ok(None);
        };
        let project: String = forgotten
            .try_get("project")
            .map_err(CatalogError::backend)?;
        let giver: String = forgotten
            .try_get("written_by")
            .map_err(CatalogError::backend)?;
        let subject = kept::subjects::read(
            &forgotten
                .try_get::<String, _>("subject_kind")
                .map_err(CatalogError::backend)?,
            &forgotten
                .try_get::<String, _>("subject_id")
                .map_err(CatalogError::backend)?,
        )?;
        giver_found_again(transaction, &project, &giver).await?;

        Ok(Some(subject))
    }

    async fn piece(
        &self,
        within: Option<&mut Transaction>,
        piece: &FeedbackId,
    ) -> Result<Option<CataloguedFeedback>, CatalogError> {
        sqlx::query(AssertSqlSafe(format!(
            "SELECT {COLUMNS} FROM feedback WHERE feedback = ?1"
        )))
        .bind(piece.to_string())
        .fetch_optional(sqlite::reader(within, &self.pool).map_err(CatalogError::backend)?)
        .await
        .map_err(CatalogError::backend)?
        .as_ref()
        .map(to_catalogued_feedback)
        .transpose()
    }

    async fn pieces(&self, pieces: &[FeedbackId]) -> Result<Vec<CataloguedFeedback>, CatalogError> {
        let asked: Vec<String> = pieces.iter().map(ToString::to_string).collect();
        let asked = serde_json::to_string(&asked).expect("ids are plain data");

        sqlx::query(AssertSqlSafe(format!(
            "SELECT {COLUMNS} FROM feedback WHERE feedback IN (SELECT value FROM json_each(?1))"
        )))
        .bind(asked)
        .fetch_all(&self.pool)
        .await
        .map_err(CatalogError::backend)?
        .iter()
        .map(to_catalogued_feedback)
        .collect()
    }

    async fn drafts_of(
        &self,
        asked: &Asked,
        writer: &Agent,
    ) -> Result<Vec<CataloguedFeedback>, CatalogError> {
        let sql = format!(
            "SELECT {COLUMNS} FROM feedback
             WHERE {ASKED} AND submitted_at IS NULL AND written_by = ?6
             ORDER BY written_at, feedback"
        );
        let rows = asking(sql, asked)
            .bind(kept::writers::to_column(writer))
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        to_all_catalogued_feedback(&rows)
    }

    async fn submitted(
        &self,
        asked: &Asked,
        status: Option<Status>,
        page: &Page,
    ) -> Result<Vec<CataloguedFeedback>, CatalogError> {
        let (onwards, direction) = match page.order {
            Order::Oldest => (">", "ASC"),
            Order::Newest => ("<", "DESC"),
        };
        let sql = format!(
            "SELECT {COLUMNS} FROM feedback
             WHERE {ASKED} AND submitted_at IS NOT NULL
               AND (?6 IS NULL OR done = ?6)
               AND (?7 IS NULL
                    OR NOT EXISTS (SELECT 1 FROM feedback after WHERE after.feedback = ?7)
                    OR (submitted_at, written_at, feedback) {onwards}
                       (SELECT after.submitted_at, after.written_at, after.feedback
                        FROM feedback after WHERE after.feedback = ?7))
             ORDER BY submitted_at {direction}, written_at {direction}, feedback {direction}
             LIMIT COALESCE(?8, -1)"
        );
        let rows = asking(sql, asked)
            .bind(status.map(|status| status == Status::Done))
            .bind(page.after.clone())
            .bind(
                page.at_most
                    .map(|most| i64::try_from(most).unwrap_or(i64::MAX)),
            )
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        to_all_catalogued_feedback(&rows)
    }

    async fn pending(&self, asked: &Asked) -> Result<Pending, CatalogError> {
        let sql = format!(
            "SELECT place_kind, place_id FROM feedback
             WHERE {ASKED} AND submitted_at IS NOT NULL AND NOT done AND kind = 'comment'"
        );
        let rows = asking(sql, asked)
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        let mut pending = Pending::default();
        for row in rows {
            let kind: Option<String> = row.try_get("place_kind").map_err(CatalogError::backend)?;
            let id: Option<String> = row.try_get("place_id").map_err(CatalogError::backend)?;
            match (kind.as_deref(), id) {
                (Some("scene"), Some(scene)) => {
                    *pending.scenes.entry(scene.into()).or_insert(0) += 1;
                }
                (Some("section"), Some(section)) => {
                    *pending.sections.entry(section.into()).or_insert(0) += 1;
                }
                _ => {}
            }
            pending.total += 1;
        }

        Ok(pending)
    }

    async fn drafts_on(
        &self,
        subject: &Subject,
        after: Option<&FeedbackId>,
        at_most: usize,
    ) -> Result<Vec<FeedbackId>, CatalogError> {
        let (kind, id) = kept::subjects::to_columns(subject);

        sqlx::query(DRAFTS_ON)
            .bind(kind)
            .bind(id)
            .bind(after.map(ToString::to_string))
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(|row| {
                let piece: String = row.try_get("feedback").map_err(CatalogError::backend)?;

                FeedbackId::from_str(&piece).map_err(CatalogError::backend)
            })
            .collect()
    }

    async fn pieces_on(
        &self,
        subject: &Subject,
        after: Option<&FeedbackId>,
        at_most: usize,
    ) -> Result<Vec<FeedbackId>, CatalogError> {
        let (kind, id) = kept::subjects::to_columns(subject);

        sqlx::query(PIECES_ON)
            .bind(kind)
            .bind(id)
            .bind(after.map(ToString::to_string))
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(|row| {
                let piece: String = row.try_get("feedback").map_err(CatalogError::backend)?;

                FeedbackId::from_str(&piece).map_err(CatalogError::backend)
            })
            .collect()
    }

    async fn given_by(
        &self,
        writer: &Agent,
        after: Option<&FeedbackId>,
        at_most: usize,
    ) -> Result<Vec<FeedbackId>, CatalogError> {
        sqlx::query(GIVEN_BY)
            .bind(kept::writers::to_column(writer))
            .bind(after.map(ToString::to_string))
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(|row| {
                let piece: String = row.try_get("feedback").map_err(CatalogError::backend)?;

                FeedbackId::from_str(&piece).map_err(CatalogError::backend)
            })
            .collect()
    }

    async fn givers_on(&self, subject: &Subject) -> Result<Vec<Agent>, CatalogError> {
        let (kind, id) = kept::subjects::to_columns(subject);

        sqlx::query(GIVERS_ON)
            .bind(kind)
            .bind(id)
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(|row| {
                let giver: String = row.try_get("written_by").map_err(CatalogError::backend)?;

                kept::writers::read(&giver)
            })
            .collect()
    }

    async fn givers_in(&self, project: &ProjectLink) -> Result<Vec<Agent>, CatalogError> {
        sqlx::query(GIVERS_IN)
            .bind(project.as_str())
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(|row| {
                let giver: String = row.try_get("giver").map_err(CatalogError::backend)?;

                kept::writers::read(&giver)
            })
            .collect()
    }

    async fn counted_on(
        &self,
        subjects: &[Subject],
        asker: &Agent,
    ) -> Result<Vec<Counted>, CatalogError> {
        let asked = as_json(
            &subjects
                .iter()
                .map(kept::subjects::to_columns)
                .map(|(kind, id)| [kind, id])
                .collect::<Vec<[String; 2]>>(),
        );
        let mut counts: HashMap<(String, String), (usize, usize, usize)> = HashMap::new();
        for row in sqlx::query(COUNTED_ON)
            .bind(asked)
            .bind(kept::writers::to_column(asker))
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
        {
            let kind: String = row.try_get("subject_kind").map_err(CatalogError::backend)?;
            let id: String = row.try_get("subject_id").map_err(CatalogError::backend)?;
            let submitted: i64 = row.try_get("submitted").map_err(CatalogError::backend)?;
            let not_done: i64 = row.try_get("not_done").map_err(CatalogError::backend)?;
            let your_drafts: i64 = row.try_get("your_drafts").map_err(CatalogError::backend)?;
            counts.insert(
                (kind, id),
                (
                    usize::try_from(submitted).map_err(CatalogError::backend)?,
                    usize::try_from(not_done).map_err(CatalogError::backend)?,
                    usize::try_from(your_drafts).map_err(CatalogError::backend)?,
                ),
            );
        }

        Ok(subjects
            .iter()
            .map(|subject| {
                let (submitted, not_done, your_drafts) = counts
                    .get(&kept::subjects::to_columns(subject))
                    .copied()
                    .unwrap_or_default();

                Counted {
                    subject: subject.clone(),
                    submitted,
                    not_done,
                    your_drafts,
                }
            })
            .collect())
    }
}
