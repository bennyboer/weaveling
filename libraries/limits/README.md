# limits

How many of one thing may be kept in one place. This library holds only how a limit is checked and refused. Each feature holds its own limits as constants in its core, next to where it checks them. The table lists them all.

**A `Limit` names what it limits and how many may be kept.** `assert_room_for(adding, held)` refuses adding so many where so many are held already, if that would pass the limit. The refusal is a `LimitReached`, which names what is limited and how many may be kept. A feature wraps it in its own error, and its REST adapter answers it with `Problem::limit_reached`: `409 limit-reached`, with `most` saying how many may be kept. The client words every such refusal alike (`refused-limit-reached`).

| Limit | Most | Checked by |
|---|---|---|
| `projects_core::PROJECTS_PER_ACCOUNT` | 200 | projects, starting one: those the account is a member of, and those in the trash it owns; the operator sets it otherwise with `limits.projects_each_account` |
| `scenes_core::SCENES_PER_PROJECT` | 10,000 | scenes, creating one, counted in the transaction it is created in |
| `ideas_core::IDEAS_PER_PROJECT` | 10,000 | ideas, capturing one |
| `outline_core::SECTIONS_PER_OUTLINE` | 5,000 | the outline aggregate, adding a section |
| `outline_core::SECTION_DEPTH` | 10 | the outline aggregate, adding, moving or demoting a section; a section at the top lies one deep |
| `scenes_core::IDEA_LINKS_PER_SCENE` | 500 | scenes, linking an idea not linked yet |
| `readings_core::READING_COPIES_PER_PROJECT` | 100 | readings, making a copy |
| `feedback_core::COMMENTS_PER_READING_COPY` | 10,000 | feedback, drafting on a copy |
| `feedback_core::REPLIES_PER_COMMENT` | 500 | feedback, replying |
| `feedback_core::DRAFTS_PER_READING_COPY` | 1,000 | feedback, drafting, for each giver |
| `invitations_core::MEMBERS_PER_PROJECT` | 100 | invitations, inviting into a project |
| `invitations_core::OPEN_INVITATIONS_PER_PROJECT` | 200 | invitations, inviting into a project: the people with an invitation open, each counted once |
| `guests_core::OPEN_INVITATIONS_PER_SUBJECT` | 200 | guests, inviting onto a project or a reading copy |
| `guests_core::GUESTS_PER_PROJECT` | 1,000 | guests, joining: a guest beyond it still joins, but the project does not know them to invite again |
| `guests_core::JOINING_BY_ONE_LINK` | 1,000 | guests, the `at_most` of a link made for anyone |
| `accounts_core::SESSIONS_PER_ACCOUNT` | 50 | accounts, beginning a session ends the oldest beyond it |
| `accounts_core::SESSIONS_OWING_PER_ACCOUNT` | 10 | accounts, the same for sessions that still owe a second factor, counted apart |

**Most counts lag a little.** Many features count from a list kept a moment after each change, so two requests at once, or one right after another, may pass a limit by one or two. The limits are there so that no account fills the instance, not to be exact. Scenes count in the transaction a scene is created in, and the outline and the sessions are exact.
