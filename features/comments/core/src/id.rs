ids::id!(CommentId, "comment_");

mod submission {
    ids::id!(SubmissionId, "submission_");
}

pub use submission::SubmissionId;
