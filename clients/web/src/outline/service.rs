use outline_contract::{
    AddSectionRequest, AddedSectionResponse, AttachRequest, AttachmentDTO, ChangedSectionDTO,
    MoveSectionRequest, OpenOutlineRequest, OutlineChangeDTO, OutlineDTO, PlacedSectionDTO,
    RestoreSectionRequest, RetitleSectionRequest, refused,
};

use crate::outline::model::{
    Attachment, Outline, OutlineChange, OutlineId, Section, SectionChange, SectionId, Sections,
};
use crate::projects::model::ProjectId;
use crate::shared::networking::http;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::request::{Request, Response};

const OUTLINES: &str = "/api/outlines";
const SUBJECT: &str = "outline";
const OPENED_IN: &str = "project";

pub async fn open(project: &ProjectId) -> Result<Outline, ApiError> {
    let payload = OpenOutlineRequest {
        project: project.to_string(),
    };
    let response = http::sent_with(Request::post(OUTLINES), &payload).await?;

    let found: OutlineDTO = http::parsed(response, OPENED_IN).await?;

    Ok(crate::outline::service::to_outline(found))
}

/// A section to add to an outline: under which section and after which, with its title.
pub struct NewSection<'a> {
    pub outline: &'a OutlineId,
    pub under: Option<SectionId>,
    pub after: Option<SectionId>,
    pub title: &'a str,
    /// The version of the outline the adding is decided on.
    pub on: u64,
}

pub async fn add(section: NewSection<'_>) -> Result<(SectionId, OutlineChange), ApiError> {
    let NewSection {
        outline,
        under,
        after,
        title,
        on,
    } = section;
    let payload = AddSectionRequest {
        under: under.map(|under| under.to_string()),
        after: after.map(|after| after.to_string()),
        title: title.to_owned(),
    };
    let response = http::sent_with(
        http::made_on(Request::post(&format!("{OUTLINES}/{outline}/sections")), on),
        &payload,
    )
    .await?;
    let added: AddedSectionResponse = http::parsed(answered(response).await?, SUBJECT).await?;

    Ok((
        SectionId::from(added.section),
        crate::outline::service::to_outline_change(added.outline),
    ))
}

pub async fn retitle(
    outline: &OutlineId,
    section: &SectionId,
    title: &str,
    on: u64,
) -> Result<OutlineChange, ApiError> {
    let payload = RetitleSectionRequest {
        title: title.to_owned(),
    };
    let response = http::sent_with(
        http::made_on(
            Request::patch(&format!("{OUTLINES}/{outline}/sections/{section}")),
            on,
        ),
        &payload,
    )
    .await?;

    changed(response).await
}

/// A section to be placed: in which outline, at which version of it,
/// under which section, or at the top where there is none, and after which sibling, or first where there is none.
pub struct Placement<'a> {
    pub outline: &'a OutlineId,
    pub section: &'a SectionId,
    pub under: Option<SectionId>,
    pub after: Option<SectionId>,
    /// The version of the outline the placing is decided on.
    pub on: u64,
}

pub async fn place(placement: Placement<'_>) -> Result<OutlineChange, ApiError> {
    let Placement {
        outline,
        section,
        under,
        after,
        on,
    } = placement;
    let payload = MoveSectionRequest {
        under: under.map(|under| under.to_string()),
        after: after.map(|after| after.to_string()),
    };
    let response = http::sent_with(
        http::made_on(
            Request::put(&format!("{OUTLINES}/{outline}/sections/{section}/place")),
            on,
        ),
        &payload,
    )
    .await?;

    changed(response).await
}

pub async fn promote(
    outline: &OutlineId,
    section: &SectionId,
    on: u64,
) -> Result<OutlineChange, ApiError> {
    urged(outline, section, "promote", on).await
}

pub async fn demote(
    outline: &OutlineId,
    section: &SectionId,
    on: u64,
) -> Result<OutlineChange, ApiError> {
    urged(outline, section, "demote", on).await
}

pub async fn remove(
    outline: &OutlineId,
    section: &SectionId,
    on: u64,
) -> Result<OutlineChange, ApiError> {
    let response = http::sent(http::made_on(
        Request::delete(&format!("{OUTLINES}/{outline}/sections/{section}")),
        on,
    ))
    .await?;

    changed(response).await
}

/// A removed section to put back with its id: where it sat, its title, the sections that were inside it
/// and what was attached to it, in their order.
pub struct Restoration<'a> {
    pub outline: &'a OutlineId,
    pub section: &'a SectionId,
    pub under: Option<SectionId>,
    pub after: Option<SectionId>,
    pub title: &'a str,
    pub children: &'a [SectionId],
    pub attachments: &'a [Attachment],
    /// The version of the outline the restoring is decided on.
    pub on: u64,
}

pub async fn restore(restoration: Restoration<'_>) -> Result<OutlineChange, ApiError> {
    let Restoration {
        outline,
        section,
        under,
        after,
        title,
        children,
        attachments,
        on,
    } = restoration;
    let payload = RestoreSectionRequest {
        under: under.map(|under| under.to_string()),
        after: after.map(|after| after.to_string()),
        title: title.to_owned(),
        children: children.iter().map(ToString::to_string).collect(),
        attachments: attachments.iter().map(to_dto).collect(),
    };
    let response = http::sent_with(
        http::made_on(
            Request::post(&format!("{OUTLINES}/{outline}/sections/{section}/restore")),
            on,
        ),
        &payload,
    )
    .await?;

    changed(response).await
}

/// A scene or an idea to attach to a section of an outline, after the attachment it follows there, if any.
pub struct NewAttachment<'a> {
    pub outline: &'a OutlineId,
    pub attachment: &'a Attachment,
    pub to: &'a SectionId,
    pub after: Option<Attachment>,
    /// The version of the outline the attaching is decided on.
    pub on: u64,
}

pub async fn attach(attaching: NewAttachment<'_>) -> Result<OutlineChange, ApiError> {
    let NewAttachment {
        outline,
        attachment,
        to,
        after,
        on,
    } = attaching;
    let payload = AttachRequest {
        attachment: to_dto(attachment),
        section: to.to_string(),
        after: after.as_ref().map(to_dto),
    };
    let response = http::sent_with(
        http::made_on(
            Request::post(&format!("{OUTLINES}/{outline}/attachments")),
            on,
        ),
        &payload,
    )
    .await?;

    changed(response).await
}

pub async fn detach(outline: &OutlineId, attachment: &Attachment, on: u64) -> Result<(), ApiError> {
    let (kind, id) = match attachment {
        Attachment::Scene(scene) => ("scenes", scene.to_string()),
        Attachment::Idea(idea) => ("ideas", idea.to_string()),
    };
    let response = http::sent(http::made_on(
        Request::delete(&format!("{OUTLINES}/{outline}/attachments/{kind}/{id}")),
        on,
    ))
    .await?;

    http::checked(answered(response).await?, SUBJECT)
        .await
        .map(|_| ())
}

const TOLD_AS_THEY_ARE: [&str; 2] = [refused::TITLE_TOO_LONG, refused::TITLE_CONTROL_CHARACTER];

async fn changed(response: Response) -> Result<OutlineChange, ApiError> {
    let found: OutlineChangeDTO = http::parsed(answered(response).await?, SUBJECT).await?;

    Ok(crate::outline::service::to_outline_change(found))
}

async fn answered(response: Response) -> Result<Response, ApiError> {
    if !matches!(response.status(), 404 | 422) {
        return Ok(response);
    }

    let rejection = http::rejection(response).await;
    if let ApiError::Rejected(refusal) = &rejection
        && refusal
            .kind
            .as_deref()
            .is_some_and(|kind| TOLD_AS_THEY_ARE.contains(&kind))
    {
        return Err(rejection);
    }

    Err(ApiError::Overtaken)
}

async fn urged(
    outline: &OutlineId,
    section: &SectionId,
    how: &str,
    on: u64,
) -> Result<OutlineChange, ApiError> {
    let response = http::sent(http::made_on(
        Request::post(&format!("{OUTLINES}/{outline}/sections/{section}/{how}")),
        on,
    ))
    .await?;

    changed(response).await
}

fn to_dto(attachment: &Attachment) -> AttachmentDTO {
    match attachment {
        Attachment::Scene(scene) => AttachmentDTO::Scene {
            id: scene.to_string(),
        },
        Attachment::Idea(idea) => AttachmentDTO::Idea {
            id: idea.to_string(),
        },
    }
}

fn to_outline(dto: OutlineDTO) -> Outline {
    Outline {
        id: OutlineId::from(dto.id),
        version: dto.version,
        sections: Sections::of(
            dto.sections
                .into_iter()
                .map(crate::outline::service::to_section),
        ),
    }
}

fn to_section(dto: PlacedSectionDTO) -> Section {
    Section {
        section: SectionId::from(dto.section),
        parent: dto.parent.map(SectionId::from),
        title: dto.title,
        attachments: dto
            .attachments
            .into_iter()
            .map(crate::outline::model::to_attachment)
            .collect(),
    }
}

fn to_outline_change(dto: OutlineChangeDTO) -> OutlineChange {
    OutlineChange {
        id: OutlineId::from(dto.id),
        since: dto.since,
        version: dto.version,
        sections: dto
            .sections
            .into_iter()
            .map(crate::outline::service::to_section_change)
            .collect(),
    }
}

fn to_section_change(dto: ChangedSectionDTO) -> SectionChange {
    SectionChange {
        id: SectionId::from(dto.section),
        parent: dto.parent.map(SectionId::from),
        title: dto.title,
        attachments: dto.attachments.map(|attachments| {
            attachments
                .into_iter()
                .map(crate::outline::model::to_attachment)
                .collect()
        }),
    }
}
