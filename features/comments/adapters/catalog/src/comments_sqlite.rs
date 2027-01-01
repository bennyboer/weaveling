use std::collections::{HashMap, HashSet};
use std::str::FromStr;

use async_trait::async_trait;
use comments_core::{
    Asked, CatalogError, CataloguedComment, CommentCatalog, CommentId, Counted, Order, Page,
    Pending, Places, ProjectLink, Status, Subject, WithTheirComments,
};
use eventsourcing::Agent;
use sqlx::query::Query;
use sqlx::sqlite::{SqliteArguments, SqliteRow};
use sqlx::{AssertSqlSafe, Row, Sqlite, SqlitePool};
use time::OffsetDateTime;
use transactions::Transaction;
use transactions::sqlite;

use crate::kept;

const COLUMNS: &str = "comment, project, about, text, written_by_kind, written_by_id, written_at, submitted_at, edited, done, visibility, in_the_trash";

const KEEP: &str = "
    INSERT INTO comments (comment, project, subject_kind, subject_id, place_kind, place_id, about,
                          text, written_by_kind, written_by_id, written_at, submitted_at, edited,
                          done, visibility, in_the_trash)
    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
    ON CONFLICT (comment) DO UPDATE
    SET project = excluded.project, subject_kind = excluded.subject_kind,
        subject_id = excluded.subject_id, place_kind = excluded.place_kind,
        place_id = excluded.place_id, about = excluded.about, text = excluded.text,
        written_by_kind = excluded.written_by_kind, written_by_id = excluded.written_by_id,
        written_at = excluded.written_at, submitted_at = excluded.submitted_at,
        edited = excluded.edited, done = excluded.done, visibility = excluded.visibility,
        in_the_trash = excluded.in_the_trash
";

/// Who wrote a piece as it was kept before, so the givers they were among are found again as it changes hands.
const WRITTEN_BY: &str = "SELECT written_by_kind, written_by_id FROM comments WHERE comment = ?1";

const FORGET: &str = "DELETE FROM comments WHERE comment = ?1 RETURNING project, written_by_kind, written_by_id, subject_kind, subject_id";

/// Which pieces are asked for, as the first eight parameters name them, each list as JSON:
/// the project; the subjects as `[kind, id]`, none if not asked by; the places likewise; the givers likewise;
/// the visibilities held besides, whoever left them, where only some givers are asked for;
/// as the sixth, the one visibility asked for, if any;
/// and as the seventh and eighth whoever reads them, whose comments for themselves alone are held alone.
/// With no subjects named it is comments on the work alone, as replies are asked for by the piece they are given on.
const ASKED: &str = "
    (?1 IS NULL OR project = ?1)
    AND ((?2 IS NULL AND subject_kind <> 'comment') OR (subject_kind, subject_id) IN (
        SELECT json_extract(value, '$[0]'), json_extract(value, '$[1]') FROM json_each(?2)))
    AND (?3 IS NULL OR (place_kind, place_id) IN (
        SELECT json_extract(value, '$[0]'), json_extract(value, '$[1]') FROM json_each(?3)))
    AND (?4 IS NULL
         OR (written_by_kind, written_by_id) IN (
             SELECT json_extract(value, '$[0]'), json_extract(value, '$[1]') FROM json_each(?4))
         OR visibility IN (SELECT value FROM json_each(?5)))
    AND (?6 IS NULL OR visibility = ?6)
    AND (visibility <> 'private' OR (written_by_kind = ?7 AND written_by_id = ?8))
";

const GIVERS_IN: &str = "SELECT giver_kind, giver_id FROM givers WHERE project = ?1 ORDER BY submitted_at, written_at, comment";

/// Whoever gave on the subject, and whoever replied to what was given there, each part found by its subject.
const GIVERS_ON: &str = "
    SELECT written_by_kind, written_by_id FROM comments
    WHERE subject_kind = ?1 AND subject_id = ?2
      AND submitted_at IS NOT NULL AND text IS NOT NULL AND NOT in_the_trash
      AND visibility <> 'private'
    UNION
    SELECT reply.written_by_kind, reply.written_by_id FROM comments AS given
    JOIN comments AS reply ON reply.subject_kind = 'comment' AND reply.subject_id = given.comment
    WHERE given.subject_kind = ?1 AND given.subject_id = ?2
      AND reply.submitted_at IS NOT NULL AND reply.text IS NOT NULL AND NOT reply.in_the_trash
      AND reply.visibility <> 'private'
";

/// The comments named that anyone but their writer replied to, in replies others may see.
const REPLIED_TO_BY_OTHERS: &str = "
    SELECT DISTINCT given.comment FROM comments AS given
    JOIN comments AS reply ON reply.subject_kind = 'comment' AND reply.subject_id = given.comment
    WHERE given.comment IN (SELECT value FROM json_each(?1))
      AND reply.submitted_at IS NOT NULL AND reply.text IS NOT NULL AND NOT reply.in_the_trash
      AND reply.visibility <> 'private'
      AND NOT (reply.written_by_kind = given.written_by_kind AND reply.written_by_id = given.written_by_id)
";

/// A giver's row made again from their first piece submitted in the project, or gone with the last of them.
const FORGET_GIVER: &str =
    "DELETE FROM givers WHERE project = ?1 AND giver_kind = ?2 AND giver_id = ?3";

const FIND_GIVER: &str = "
    INSERT INTO givers (project, giver_kind, giver_id, submitted_at, written_at, comment)
    SELECT project, written_by_kind, written_by_id, submitted_at, written_at, comment
    FROM comments
    WHERE project = ?1 AND written_by_kind = ?2 AND written_by_id = ?3
      AND submitted_at IS NOT NULL AND subject_kind <> 'comment' AND text IS NOT NULL
      AND NOT in_the_trash AND visibility <> 'private'
    ORDER BY submitted_at, written_at, comment
    LIMIT 1
";

const IDS_AFTER: &str = "SELECT comment FROM comments WHERE comment > ?1 ORDER BY comment LIMIT ?2";

const COUNT: &str = "SELECT count(*) FROM comments";

const DRAFTS_ON: &str = "SELECT comment FROM comments WHERE subject_kind = ?1 AND subject_id = ?2 AND submitted_at IS NULL AND (?3 IS NULL OR comment > ?3) ORDER BY comment LIMIT ?4";

const GIVEN_BY: &str = "SELECT comment FROM comments WHERE written_by_kind = ?1 AND written_by_id = ?2 AND submitted_at IS NOT NULL AND (?3 IS NULL OR comment > ?3) ORDER BY comment LIMIT ?4";

const PIECES_ON: &str = "SELECT comment FROM comments WHERE subject_kind = ?1 AND subject_id = ?2 AND (?3 IS NULL OR comment > ?3) ORDER BY comment LIMIT ?4";

const LAY_WRITER_TOMBSTONE: &str = "
    INSERT INTO writer_tombstones (writer_kind, writer_id, with_their_comments, laid_at)
    VALUES (?1, ?2, ?3, ?4)
    ON CONFLICT DO NOTHING
";

const WHAT_GONE_WRITER_ASKED_FOR_COMMENTS: &str =
    "SELECT with_their_comments FROM writer_tombstones WHERE writer_kind = ?1 AND writer_id = ?2";

const FORGET_OLD_WRITER_TOMBSTONES: &str = "
    DELETE FROM writer_tombstones WHERE (writer_kind, writer_id) IN (
        SELECT writer_kind, writer_id FROM writer_tombstones
        WHERE laid_at < ?1
        ORDER BY laid_at, writer_kind, writer_id
        LIMIT ?2
    )
";

const COUNTED_ON: &str = "
    SELECT subject_kind, subject_id,
           COUNT(*) FILTER (WHERE submitted_at IS NOT NULL AND NOT in_the_trash AND (visibility <> 'private' OR ?2 = 'system' OR (written_by_kind = ?2 AND written_by_id = ?3))) AS submitted,
           COUNT(*) FILTER (WHERE submitted_at IS NOT NULL AND NOT done AND NOT in_the_trash AND visibility <> 'readers' AND (visibility <> 'private' OR ?2 = 'system' OR (written_by_kind = ?2 AND written_by_id = ?3))) AS not_done,
           COUNT(*) FILTER (WHERE submitted_at IS NULL AND written_by_kind = ?2 AND written_by_id = ?3) AS your_drafts
    FROM comments
    WHERE (subject_kind, subject_id) IN (
        SELECT json_extract(value, '$[0]'), json_extract(value, '$[1]') FROM json_each(?1))
    GROUP BY subject_kind, subject_id
";

/// Keeps a giver's row as their pieces in the project now stand, in the transaction that changed them.
async fn giver_found_again(
    transaction: &mut Transaction,
    project: &str,
    (giver_kind, giver_id): (&str, &str),
) -> Result<(), CatalogError> {
    for refreshing in [FORGET_GIVER, FIND_GIVER] {
        sqlx::query(refreshing)
            .bind(project)
            .bind(giver_kind)
            .bind(giver_id)
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;
    }

    Ok(())
}

pub struct SqliteCommentCatalog {
    pool: SqlitePool,
}

impl SqliteCommentCatalog {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

fn as_json<T: serde::Serialize>(listed: &T) -> String {
    serde_json::to_string(listed).expect("what is asked for is plain data")
}

/// A query with the pieces asked for bound as its first eight parameters.
/// The SQL is built only from this module's constants, so it holds nothing anyone asked with.
fn asking(sql: String, asked: &Asked) -> Query<'static, Sqlite, SqliteArguments> {
    let (reader_kind, reader_id) = asked
        .read_by
        .as_ref()
        .map(kept::writers::to_columns)
        .map_or((None, None), |(kind, id)| (Some(kind), Some(id)));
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
                .map(kept::writers::to_columns)
                .map(|(kind, id)| [kind.to_owned(), id])
                .collect::<Vec<[String; 2]>>(),
        )
    });

    sqlx::query(AssertSqlSafe(sql))
        .bind(asked.project.clone())
        .bind(subjects)
        .bind(places)
        .bind(givers)
        .bind(as_json(
            &asked
                .visibilities_from_anyone
                .iter()
                .map(|visibility| kept::comments::to_visibility_column(*visibility))
                .collect::<Vec<&str>>(),
        ))
        .bind(asked.seen_by.map(kept::comments::to_visibility_column))
        .bind(reader_kind)
        .bind(reader_id)
}

/// Whoever a row names in the two columns given, as their kind and their id.
fn writer_in(row: &SqliteRow, kind: &str, id: &str) -> Result<Agent, CatalogError> {
    let kind: String = row.try_get(kind).map_err(CatalogError::backend)?;
    let id: String = row.try_get(id).map_err(CatalogError::backend)?;

    kept::writers::read(&kind, &id)
}

fn to_catalogued_comment(row: &SqliteRow) -> Result<CataloguedComment, CatalogError> {
    let id: String = row.try_get("comment").map_err(CatalogError::backend)?;
    let project: String = row.try_get("project").map_err(CatalogError::backend)?;
    let about: String = row.try_get("about").map_err(CatalogError::backend)?;
    let visibility: String = row.try_get("visibility").map_err(CatalogError::backend)?;
    let comment: Option<String> = row.try_get("text").map_err(CatalogError::backend)?;
    let written_at: i64 = row.try_get("written_at").map_err(CatalogError::backend)?;
    let submitted_at: Option<i64> = row.try_get("submitted_at").map_err(CatalogError::backend)?;

    Ok(CataloguedComment {
        id: CommentId::from_str(&id).map_err(CatalogError::backend)?,
        project: ProjectLink::from(project),
        about: kept::comments::to_about(&about)?,
        visibility: kept::comments::to_visibility(&visibility)?,
        text: comment
            .as_deref()
            .map(kept::comments::to_comment)
            .transpose()?,
        written_by: crate::comments_sqlite::writer_in(row, "written_by_kind", "written_by_id")?,
        written_at: kept::moments::read(written_at)?,
        submitted_at: submitted_at.map(kept::moments::read).transpose()?,
        edited: row.try_get("edited").map_err(CatalogError::backend)?,
        done: row.try_get("done").map_err(CatalogError::backend)?,
        in_the_trash: row.try_get("in_the_trash").map_err(CatalogError::backend)?,
    })
}

fn to_all_catalogued_comments(rows: &[SqliteRow]) -> Result<Vec<CataloguedComment>, CatalogError> {
    rows.iter().map(to_catalogued_comment).collect()
}

#[async_trait]
impl CommentCatalog for SqliteCommentCatalog {
    async fn keep(
        &self,
        transaction: &mut Transaction,
        piece: &CataloguedComment,
    ) -> Result<(), CatalogError> {
        let (subject_kind, subject_id) = kept::subjects::to_columns(&piece.about.subject());
        let (place_kind, place_id) = kept::comments::to_place_columns(&piece.about);
        let (writer_kind, writer_id) = kept::writers::to_columns(&piece.written_by);
        let written_before: Option<(String, String)> = sqlx::query_as(WRITTEN_BY)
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
            .bind(kept::comments::to_about_column(&piece.about))
            .bind(piece.text.as_ref().map(kept::comments::to_comment_column))
            .bind(writer_kind)
            .bind(&writer_id)
            .bind(clock::in_microseconds(piece.written_at))
            .bind(piece.submitted_at.map(clock::in_microseconds))
            .bind(piece.edited)
            .bind(piece.done)
            .bind(kept::comments::to_visibility_column(piece.visibility))
            .bind(piece.in_the_trash)
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        let project = piece.project.as_str();
        crate::comments_sqlite::giver_found_again(transaction, project, (writer_kind, &writer_id))
            .await?;
        if let Some((kind_before, id_before)) = written_before
            && (kind_before.as_str(), id_before.as_str()) != (writer_kind, writer_id.as_str())
        {
            crate::comments_sqlite::giver_found_again(
                transaction,
                project,
                (&kind_before, &id_before),
            )
            .await?;
        }

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        piece: &CommentId,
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
        let giver_kind: String = forgotten
            .try_get("written_by_kind")
            .map_err(CatalogError::backend)?;
        let giver_id: String = forgotten
            .try_get("written_by_id")
            .map_err(CatalogError::backend)?;
        let subject = kept::subjects::read(
            &forgotten
                .try_get::<String, _>("subject_kind")
                .map_err(CatalogError::backend)?,
            &forgotten
                .try_get::<String, _>("subject_id")
                .map_err(CatalogError::backend)?,
        )?;
        crate::comments_sqlite::giver_found_again(transaction, &project, (&giver_kind, &giver_id))
            .await?;

        Ok(Some(subject))
    }

    async fn piece(
        &self,
        within: Option<&mut Transaction>,
        piece: &CommentId,
    ) -> Result<Option<CataloguedComment>, CatalogError> {
        sqlx::query(AssertSqlSafe(format!(
            "SELECT {COLUMNS} FROM comments WHERE comment = ?1"
        )))
        .bind(piece.to_string())
        .fetch_optional(sqlite::reader(within, &self.pool).map_err(CatalogError::backend)?)
        .await
        .map_err(CatalogError::backend)?
        .as_ref()
        .map(to_catalogued_comment)
        .transpose()
    }

    async fn pieces(&self, pieces: &[CommentId]) -> Result<Vec<CataloguedComment>, CatalogError> {
        let asked: Vec<String> = pieces.iter().map(ToString::to_string).collect();
        let asked = serde_json::to_string(&asked).expect("ids are plain data");

        sqlx::query(AssertSqlSafe(format!(
            "SELECT {COLUMNS} FROM comments WHERE comment IN (SELECT value FROM json_each(?1))"
        )))
        .bind(asked)
        .fetch_all(&self.pool)
        .await
        .map_err(CatalogError::backend)?
        .iter()
        .map(to_catalogued_comment)
        .collect()
    }

    async fn ids_after(
        &self,
        after: Option<CommentId>,
        at_most: usize,
    ) -> Result<Vec<CommentId>, CatalogError> {
        let found: Vec<String> = sqlx::query_scalar(IDS_AFTER)
            .bind(after.map(|last| last.to_string()).unwrap_or_default())
            .bind(at_most as i64)
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        found
            .iter()
            .map(|piece| CommentId::from_str(piece).map_err(CatalogError::backend))
            .collect()
    }

    async fn count(&self) -> Result<u64, CatalogError> {
        let counted: i64 = sqlx::query_scalar(COUNT)
            .fetch_one(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        Ok(counted.max(0) as u64)
    }

    async fn drafts_of(
        &self,
        asked: &Asked,
        writer: &Agent,
    ) -> Result<Vec<CataloguedComment>, CatalogError> {
        let sql = format!(
            "SELECT {COLUMNS} FROM comments
             WHERE {ASKED} AND submitted_at IS NULL AND written_by_kind = ?9 AND written_by_id = ?10
             ORDER BY written_at, comment"
        );
        let (writer_kind, writer_id) = kept::writers::to_columns(writer);
        let asked = &Asked {
            read_by: Some(writer.clone()),
            ..asked.clone()
        };
        let rows = asking(sql, asked)
            .bind(writer_kind)
            .bind(writer_id)
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        to_all_catalogued_comments(&rows)
    }

    async fn submitted(
        &self,
        asked: &Asked,
        status: Option<Status>,
        page: &Page,
    ) -> Result<Vec<CataloguedComment>, CatalogError> {
        let (onwards, direction) = match page.order {
            Order::Oldest => (">", "ASC"),
            Order::Newest => ("<", "DESC"),
        };
        let sql = format!(
            "SELECT {COLUMNS} FROM comments
             WHERE {ASKED} AND submitted_at IS NOT NULL
               AND (NOT in_the_trash OR EXISTS (
                    SELECT 1 FROM comments waiting
                    WHERE waiting.subject_kind = 'comment' AND waiting.subject_id = comments.comment
                      AND waiting.submitted_at IS NOT NULL AND NOT waiting.in_the_trash
                      AND (waiting.visibility <> 'private'
                           OR (waiting.written_by_kind = ?7
                               AND waiting.written_by_id = ?8))))
               AND (?9 IS NULL OR done = ?9)
               AND (?10 IS NULL
                    OR NOT EXISTS (SELECT 1 FROM comments after WHERE after.comment = ?10)
                    OR (submitted_at, written_at, comment) {onwards}
                       (SELECT after.submitted_at, after.written_at, after.comment
                        FROM comments after WHERE after.comment = ?10))
             ORDER BY submitted_at {direction}, written_at {direction}, comment {direction}
             LIMIT COALESCE(?11, -1)"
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

        to_all_catalogued_comments(&rows)
    }

    async fn pending(&self, asked: &Asked) -> Result<Pending, CatalogError> {
        let sql = format!(
            "SELECT place_kind, place_id FROM comments
             WHERE {ASKED} AND submitted_at IS NOT NULL AND NOT done AND NOT in_the_trash
               AND visibility <> 'readers'"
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
        after: Option<&CommentId>,
        at_most: usize,
    ) -> Result<Vec<CommentId>, CatalogError> {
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
                let piece: String = row.try_get("comment").map_err(CatalogError::backend)?;

                CommentId::from_str(&piece).map_err(CatalogError::backend)
            })
            .collect()
    }

    async fn pieces_on(
        &self,
        subject: &Subject,
        after: Option<&CommentId>,
        at_most: usize,
    ) -> Result<Vec<CommentId>, CatalogError> {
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
                let piece: String = row.try_get("comment").map_err(CatalogError::backend)?;

                CommentId::from_str(&piece).map_err(CatalogError::backend)
            })
            .collect()
    }

    async fn given_by(
        &self,
        writer: &Agent,
        after: Option<&CommentId>,
        at_most: usize,
    ) -> Result<Vec<CommentId>, CatalogError> {
        let (writer_kind, writer_id) = kept::writers::to_columns(writer);

        sqlx::query(GIVEN_BY)
            .bind(writer_kind)
            .bind(writer_id)
            .bind(after.map(ToString::to_string))
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(|row| {
                let piece: String = row.try_get("comment").map_err(CatalogError::backend)?;

                CommentId::from_str(&piece).map_err(CatalogError::backend)
            })
            .collect()
    }

    async fn lay_tombstone_of_writer(
        &self,
        transaction: &mut Transaction,
        writer: &Agent,
        with_their_comments: WithTheirComments,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        let (writer_kind, writer_id) = kept::writers::to_columns(writer);
        sqlx::query(LAY_WRITER_TOMBSTONE)
            .bind(writer_kind)
            .bind(writer_id)
            .bind(kept::writers::to_with_their_comments_column(
                with_their_comments,
            ))
            .bind(clock::in_microseconds(at))
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn what_gone_writer_asked_for_comments(
        &self,
        within: Option<&mut Transaction>,
        writer: &Agent,
    ) -> Result<Option<WithTheirComments>, CatalogError> {
        let (writer_kind, writer_id) = kept::writers::to_columns(writer);
        let with_their_comments: Option<String> =
            sqlx::query_scalar(WHAT_GONE_WRITER_ASKED_FOR_COMMENTS)
                .bind(writer_kind)
                .bind(writer_id)
                .fetch_optional(sqlite::reader(within, &self.pool).map_err(CatalogError::backend)?)
                .await
                .map_err(CatalogError::backend)?;

        with_their_comments
            .as_deref()
            .map(kept::writers::read_with_their_comments)
            .transpose()
    }

    async fn forget_writer_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        Ok(sqlx::query(FORGET_OLD_WRITER_TOMBSTONES)
            .bind(clock::in_microseconds(before))
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .execute(sqlite::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .rows_affected())
    }

    async fn replied_to_by_others(
        &self,
        comments: &[CommentId],
    ) -> Result<HashSet<CommentId>, CatalogError> {
        let asked: Vec<String> = comments.iter().map(ToString::to_string).collect();
        let found: Vec<String> = sqlx::query_scalar(REPLIED_TO_BY_OTHERS)
            .bind(serde_json::to_string(&asked).expect("ids are plain data"))
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?;

        found
            .iter()
            .map(|piece| CommentId::from_str(piece).map_err(CatalogError::backend))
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
            .map(|row| crate::comments_sqlite::writer_in(row, "written_by_kind", "written_by_id"))
            .collect()
    }

    async fn givers_in(&self, project: &ProjectLink) -> Result<Vec<Agent>, CatalogError> {
        sqlx::query(GIVERS_IN)
            .bind(project.as_str())
            .fetch_all(&self.pool)
            .await
            .map_err(CatalogError::backend)?
            .iter()
            .map(|row| crate::comments_sqlite::writer_in(row, "giver_kind", "giver_id"))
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
        let (asker_kind, asker_id) = kept::writers::to_columns(asker);
        let mut counts: HashMap<(String, String), (usize, usize, usize)> = HashMap::new();
        for row in sqlx::query(COUNTED_ON)
            .bind(asked)
            .bind(asker_kind)
            .bind(asker_id)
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
