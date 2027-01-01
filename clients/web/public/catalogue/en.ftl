masthead-all-projects = All projects
masthead-views = Views
view-write = Write
view-read = Read
view-board = Board
view-outline = Outline
view-ideas = Ideas
view-comments = Comments
status-bar = Status

theme = Theme
theme-light = Light
theme-system = Follow the system
theme-dark = Dark

language = Language
masthead-more = More
masthead-this-project = This project
demo-note-label = About this demo
demo-note-title = Demo
demo-note = Your work is kept only in this browser. Please don't use the demo for real work.
demo-note-link = Go to weaveling.de
demo-note-afresh = Start afresh
demo-note-afresh-asked = Delete all your work in the demo and start afresh?
demo-note-hide = Hide
demo-note-show = Show the note about the demo
language-machine-translated = { $language } (machine-translated)

workspace-heading = Your projects
workspace-tagline = Bring us your tiny, fragile story ideas, and we will help you weave them into a full epic.
loading = Loading…
workspace-empty = No projects yet. Every epic starts as a little mess.
workspace-trash-link = Trash, { $count } { $count ->
        [one] project
       *[other] projects
    }

new-project-working-title = A working title…
new-project-create = Create
new-project-dialog = New project
new-project-confirm = Create project
new-project-setting-up = Setting up your project…

project-more-actions = More actions
project-rename = Rename
project-trash = Move to trash
project-rename-save = Save
project-rename-cancel = Cancel

trash-project-dialog = Move this project to the trash?
trash-project-fate = “{ $name }” can be restored from the trash for 30 days. Then it is gone for good.
trash-project-confirm = Move to trash
trash-heading = Trash
trash-empty = Nothing is in the trash.
trash-kept-until = Can be restored until { $moment }
trash-gone-soon = { $days ->
        [one] Gone for good in 1 day
       *[other] Gone for good in { $days } days
    }
trash-restore = Restore
project-trash-lead = Deleted scenes and ideas of this project stay here for 30 days. Then they are gone for good.
project-trash-link = Trash, { $count } { $count ->
        [one] deleted thing
       *[other] deleted things
    }
trashed-kind-scene = Scene
trashed-kind-idea = Idea
trashed-kind-comment = Comment
trashed-comment-untitled = A comment that said nothing
trashed-within-reading-copy = In “{ $copy }”
trashed-within-comment = A reply
trashed-taken-along-comment = { $count ->
        [one] 1 reply
       *[other] { $count } replies
    }
trashed-private = Only you
trashed-by = Deleted by { $who }
trash-delete-now = Delete now
asked-delete-now = Delete for good?
asked-delete-now-told = “{ $title }” will be gone for good. This cannot be undone.


details-title = Title
details-work-language = Language of the work
details-work-language-unset = Not set
details-work-language-hint = The language your work is written in. Hyphenation and quotation marks follow it.
details-quotation = Quotation marks
details-quotation-as-the-language-has-it = The language's default, { $marks }
details-quotation-hint = The marks placed around dialogue when you type ".
details-description = Description
details-description-placeholder = What the work is about, in a few lines. Optional.

work-language-de = German (Deutsch)
work-language-en = English
work-language-fr = French (Français)
work-language-es = Spanish (Español)
work-language-it = Italian (Italiano)
work-language-nl = Dutch (Nederlands)
work-language-pt = Portuguese (Português)
work-language-pl = Polish (Polski)
work-language-sv = Swedish (Svenska)
work-language-da = Danish (Dansk)
work-language-nb = Norwegian (Norsk)
work-language-fi = Finnish (Suomi)
work-language-cs = Czech (Čeština)

project-details = Project details
project-details-save = Save
project-details-changing-the-marks = Changing the quotation marks from { $from } to { $to } rewrites them in every scene of the work. In a long work that takes a while.
project-details-back = Back
project-details-change-the-marks = Change the marks

restyling = Rewriting the quotation marks
restyling-waiting = Rewriting the quotation marks…
restyling-running = Rewriting the quotation marks: { $done } of { $total } { $total ->
        [one] scene
       *[other] scenes
    }.
restyling-finished = Every scene now quotes { $marks }.
restyling-close = Close

problem-not-found =
    { $subject ->
        [account] That account no longer exists.
        [appearances] Those appearances no longer exist.
        [board] That board no longer exists.
        [comment] That comment no longer exists.
        [idea] That idea no longer exists.
        [outline] That outline no longer exists.
        [project] That project no longer exists.
        [refusal] That refusal no longer exists.
        [scene] That scene no longer exists.
        [word-counts] Those word counts no longer exist.
        [work] That work no longer exists.
        [copy] That reading copy no longer exists.
       *[other] That no longer exists.
    }
problem-outdated =
    { $subject ->
        [appearances] These appearances were changed by someone else in the meantime. Close this and open it again to see the latest version.
        [board] This board was changed by someone else in the meantime. Close this and open it again to see the latest version.
        [idea] This idea was changed by someone else in the meantime. Close this and open it again to see the latest version.
        [outline] This outline was changed by someone else in the meantime. Close this and open it again to see the latest version.
        [project] This project was changed by someone else in the meantime. Close this and open it again to see the latest version.
        [refusal] This refusal was changed by someone else in the meantime. Close this and open it again to see the latest version.
        [scene] This scene was changed by someone else in the meantime. Close this and open it again to see the latest version.
        [word-counts] These word counts were changed by someone else in the meantime. Close this and open it again to see the latest version.
       *[other] This was changed by someone else in the meantime. Close this and open it again to see the latest version.
    }
problem-overtaken = Someone else changed this in the meantime, so that could not be done.
problem-offline = Could not reach the server. Please try again in a moment.
problem-unexpected = Something unexpected went wrong. Please try again.
problem-dismiss = Dismiss

refused-project-id-invalid = That is not a valid project ID.
refused-project-name-blank = A project needs a title.
refused-project-name-control-character = A title cannot hold control characters.
refused-project-name-too-long = A title can be at most { $max } characters long; this one has { $actual }.
refused-project-not-yet-open = Your project was created but cannot be opened yet. It will appear in your list in a moment.
refused-work-language-not-a-tag = “{ $tag }” is not a language tag such as “de”, “en” or “en-GB”.
refused-quotation-marks-unknown = Weaveling does not know the quotation marks “{ $name }”.
refused-project-description-control-character = A description cannot hold control characters other than line breaks.
refused-project-description-too-long = A description can be at most { $max } characters long; this one has { $actual }.
refused-project-trashed = This project has been moved to the trash in the meantime.
refused-project-not-trashed = This project is not in the trash.
refused-not-an-owner = Only an owner of this project may do this.
refused-last-owner = A project keeps at least one owner. Make someone else an owner first.
refused-not-a-member = This person is not a member of this project.
refused-role-unknown = There is no such role in a project.
refused-nobody-invited = Type an address or pick someone to invite.
refused-too-many-invited = At most { $max } people can be invited at once.
refused-channel-not-offered = This kind of notice does not come by that way.
refused-member-leaving = This account is about to be deleted, so its role cannot be changed.
refused-not-an-author = Only an author of this project may do this.
refused-reading-copy-moment-unreadable = That date could not be read.
refused-reading-copy-not-yours = Only whoever made this copy, or an owner of the project, may change it.
refused-reading-copy-name-blank = A copy needs a name.
refused-reading-copy-name-control-character = A copy's name cannot hold control characters.
refused-reading-copy-name-too-long = A copy's name can be at most { $max } characters long; this one has { $actual }.
refused-reading-copy-outside-the-work = What you chose to share is no longer in the work, or ends before it begins.
refused-reading-copy-open-beyond-deletion = A copy cannot stay open after it is deleted.
refused-reading-copy-times-earlier = A copy's dates can only move later.
refused-comment-text-blank = A comment needs a few words.
refused-comment-text-control-character = A comment cannot hold control characters.
refused-comment-text-too-long = A comment can be at most { $max } characters long; this one has { $actual }.
refused-comment-text-link-unsafe = A link can only lead to a page on the web or to an email address.
refused-comment-passage-empty = Select at least one character of the text to comment on.
refused-comment-text-link-too-long = A link can be at most { $max } characters long.
refused-comment-text-too-many-mentions = A comment can mention at most { $max } people.
refused-comment-passage-too-long = This passage is too long. Select at most { $max } characters.
refused-comment-passage-too-deep = This passage lies too deep in the text to point at.
refused-comment-not-yours = Only whoever wrote this comment may change it.
refused-comment-too-many-counted = At most { $max } are asked for at once.
refused-comment-place-unnamed = Feedback is asked for on reading copies, in a project, on scenes or on sections, one of them.
refused-comment-status-unknown = Feedback is pending or done; nothing else is asked for.
refused-comment-seen-by-unknown = Comments are seen by the readers or by the members; nothing else is asked for.
refused-comment-within-no-project = Comments within a part of the work are asked for in a project. The project is missing.
refused-comment-order-unknown = Feedback is listed oldest or newest first.
refused-comment-subject-unknown = Feedback is given on reading copies.
refused-comment-place-unknown = A place in the text is a scene or a section.
refused-comment-giver-unknown = Feedback is given locally or by an account.
refused-comment-reading-copy-closed = This reading copy is closed, so no more feedback can be given in it.
refused-comment-reading-copy-unknown = This reading copy is still being set up. Try again in a moment.
refused-comment-marked-by-authors = Only the authors and owners of the project mark feedback done.
refused-comment-for-the-readers-by-authors = Only the authors and owners of the project write comments for the readers.
refused-comment-only-me-by-members = Only the members of the project keep comments for themselves alone.
refused-comment-no-readers-there = Only the members see what this comment is on. So it can't be for the readers.
refused-comment-reply-not-marked = A reply is never marked done; mark the comment it answers instead.
refused-comment-replied-to-by-others = Someone else replied to this comment, so who sees it stays as it is.
refused-comment-reply-follows-its-thread = A reply is seen as the comment it answers. It changes only with that comment.
refused-comment-mention-unknown = Only someone in the project can be mentioned.
refused-guests-purpose-blank = Say what the link is for.
refused-guests-purpose-too-long = What the link is for can be at most { $max } characters long.
refused-guests-purpose-control-character = What the link is for has to fit on one line.
refused-guests-password-blank = The password has to say something.
refused-guests-password-too-long = The password can be at most { $max } characters long.
refused-guests-nobody-may-join = At least one person has to be able to join through the link.
refused-guests-too-many-people = At most { $max } people can be invited at once.
refused-guests-not-for-an-address = Only a link made for an email address can be mailed.
refused-guests-subject-closed = This copy is closed, so nobody could join it through a new link.
refused-guests-invitations-for-authors = Only the owners and authors of the project share it by links.
refused-guests-name-blank = Give the name the authors will see.
refused-guests-name-too-long = Your name can be at most { $max } characters long.
refused-guests-name-control-character = Your name has to fit on one line.
refused-guests-email-invalid = That doesn’t look like an email address.
refused-blocks-for-accounts = Only an account signed in can do that.
refused-blocks-email-invalid = That doesn’t look like an email address.
refused-blocks-tries-held-back = A link was asked for this address several times already. Try again in a few minutes.
refused-blocks-not-blockable = That can’t be blocked: a project only from inviting you, this instance only from mailing you.
refused-guests-password-wrong = That password doesn’t fit.
refused-guests-tries-held-back = Too many tries. Try again in a few minutes.
refused-guests-invitation-full = Everyone this link was made for has joined.
refused-guests-already-member = You are a member of this project already, so you read it there.
refused-guests-shut-out = The authors closed this to you.
refused-guests-no-session = Follow your own link to come back in.
refused-board-id-invalid = That is not a valid board ID.
refused-idea-already-pinned = This idea is already on the board.
refused-idea-not-pinned = This idea is not on the board.
refused-card-shapeless = A card needs a width and a height.
refused-card-out-of-reach = A card cannot go this far out or get this large.
refused-board-discarded = This board has been discarded in the meantime.
refused-idea-id-invalid = That is not a valid idea ID.
refused-idea-title-control-character = An idea's title cannot hold control characters.
refused-idea-title-too-long = An idea's title can be at most { $max } characters long; this one has { $actual }.
refused-idea-in-the-trash = This idea is in the trash. Restore it first.
refused-idea-not-in-the-trash = This idea is no longer in the trash.
refused-scene-in-the-trash = This scene is in the trash. Restore it first.
refused-scene-not-in-the-trash = This scene is no longer in the trash.
refused-outline-id-invalid = That is not a valid outline ID.
refused-section-title-control-character = A section's title cannot hold control characters.
refused-section-title-too-long = A section's title can be at most { $max } characters long; this one has { $actual }.
refused-outline-holds-no-such-kind = An outline holds scenes and ideas, and nothing else.
refused-section-not-found = This section is no longer in the outline.
refused-section-would-contain-itself = A section cannot be moved inside itself.
refused-section-neighbour-not-found = The item this should follow is no longer there.
refused-section-already-there = This section is already in the outline.
refused-section-not-removed = This section can no longer be restored.
refused-not-in-the-outline = This is not in the outline.
refused-outline-discarded = This outline has been discarded in the meantime.
refused-scene-id-invalid = That is not a valid scene ID.
refused-scene-title-control-character = A scene's title cannot hold control characters.
refused-scene-title-too-long = A scene's title can be at most { $max } characters long; this one has { $actual }.
refused-quotation-never-restyled = The quotation marks of this work were never rewritten.

untitled = Untitled
board = Board
board-not-on-it = Not on the board · { $count }
board-waiting = Ideas not on the board
board-every-idea-pinned = Every idea is on the board.
board-how-to-pin = Click an idea to pin it where there is room.
board-pin = Pin { $idea }
board-actions = Actions for { $idea }
board-rename = Rename { $idea }
board-open = Open { $idea }
board-unpin = Unpin { $idea }
idea-asked = What is the idea?
board-zoom = Zoom
board-zoom-out = Zoom out
board-zoom-reset = Reset the zoom
board-zoom-in = Zoom in
tray = Tray
inspector = Inspector
inspector-idea-name = Idea name
inspector-appears-in = Appears in
inspector-appears-nowhere = Not in the work yet. No section or scene uses it.
board-resize =
    { $side ->
        [top] Resize { $idea } from the top
        [bottom] Resize { $idea } from the bottom
        [left] Resize { $idea } from the left
        [right] Resize { $idea } from the right
        [top-left] Resize { $idea } from the top-left
        [top-right] Resize { $idea } from the top-right
        [bottom-left] Resize { $idea } from the bottom-left
        [bottom-right] Resize { $idea } from the bottom-right
       *[other] Resize { $idea }
    }
drawer-close =
    { $drawer ->
        [tray] Close the tray
        [contents] Close the contents
        [comments] Close the comments
       *[other] Close
    }
drawer-resize =
    { $drawer ->
        [tray] Resize the tray
        [contents] Resize the contents
        [comments] Resize the comments
       *[other] Resize
    }

scene-empty = Empty
outline-manuscript = Manuscript
outline-the-manuscript = The manuscript
outline-nothing-yet = Nothing in the work yet. Add a section to begin.
outline-add-section = Add a section
outline-not-in-the-work = Not in the work · { $count }
outline-scenes = Scenes
outline-ideas = Ideas
outline-fold = Fold { $section }
outline-section = Section { $section }
outline-actions = Actions for { $section }
outline-move = Move { $section }
outline-move-earlier = Move earlier { $section }
outline-move-later = Move later { $section }
outline-promote = Promote { $section }
outline-demote = Demote { $section }
outline-write-in = Write in { $section }
outline-remove = Remove { $section }
outline-take-out = Take { $name } out of the work
outline-scenes-waiting = Scenes not in the work
outline-every-scene-placed = Every scene has a place in the work.
outline-ideas-waiting = Ideas not in the work
outline-place = Place { $name }
outline-how-to-place = Drag it onto a section, or click it and then click where it should go. A scene becomes part of the work. An idea becomes a note next to it.
renamed-meanwhile = Renamed in the meantime
renamed-meanwhile-told = While you were editing this title, someone else renamed it to “{ $theirs }”. Yours is “{ $mine }”.
renamed-meanwhile-theirs = Take theirs
renamed-meanwhile-mine = Keep mine

ideas = Ideas
ideas-capture = Capture
ideas-empty = No ideas yet. Shoot an idea in and see where it goes.
idea-opening = Opening…

work = The work
writing-sides = Sides of the work
writing-side-work = The work
writing-side-loose = Not in the work
writing-every-scene-placed = Every scene is in the work.
heading-untitled = Untitled section
heading-first = Your work's first section
heading-next = A new section
scene-invitation = An empty scene. Start writing…
scene-text = Text of the scene
scene-next = A new scene
scene-an-empty-one = An empty scene
status-focus = Focus mode
status-focus-hint = Focus mode (Ctrl+Shift+F)
undo-hint = Undo (Ctrl+Z)
redo-hint = Redo (Ctrl+Y)
status-more = More
writing-settings = Writing settings
count-whole-work = Count the whole work
count-section = Count the section being written
count-section-shown = Count the section shown
digit-group = { "," }
words =
    { $count ->
        [one] { $shown } word
       *[other] { $shown } words
    }
words-not-in-the-work = { $words } not in the work
words-in-the-work = { $words } in the work
words-in-section = { $words } in “{ $section }”
words-in-this-section = { $words } in this section
saving = Saving…
all-saved = All saved
setting-spelling = Check spelling
setting-spelling-hint = Underlines words the browser's dictionary does not know.
setting-justified = Justified text
setting-justified-hint = Sets lines flush on both sides like a printed page, hyphenating words in the work's language.
setting-typewriter = Typewriter scrolling
setting-typewriter-hint = Keeps the line you are writing in the middle of the window.
settings-close = Close
contents = Contents
this-scene = This scene
where-you-are = Where you are
path = Path
path-home = Start
path-fold = The rest of the path
section-shown = Section shown
section-shown-whole-work = The whole work
path-invitation = Invitation
path-missing = Not found
quiet-rearranged = Someone else rearranged the work around “{ $section }”.
quiet-removed = Someone else removed “{ $section }”.
quiet-overtaken = Someone else changed the work in the meantime, so that could not be done. You now see the current version.
going-back = Back to where you left off

move-scene = Move scene
drag-to-move = Drag to move
scene-actions = Scene actions
menu-rename = Rename
menu-take-out = Take out of the work
menu-bring-in = Bring into the work…
menu-share-copy = Share…
menu-delete-scene = Delete scene
section-actions = Section actions
menu-nest = Nest under the previous section
menu-lift = Lift out a level
menu-remove-section = Remove section
add-here = Add here
menu-new-scene = New scene
menu-new-section = New section
menu-new-top-level-section = New top-level section
menu-bring-back = Bring back a scene…
scene-title = Scene title
menu-button-title = { $menu } ({ $keys })
keys-tab = Tab
keys-shift-tab = Shift+Tab
keys-shift-f10 = Shift+F10
cancel = Cancel
wizard-step = Step { $step } of { $count } · { $named }
wizard-next = Next
wizard-back = Back
asked-keep-writing = Keep writing
answer-delete = Delete
answer-remove = Remove
answer-show-it = Show it
answer-discard = Discard
answer-put-at-end = Put it at the end of the work
answer-take-out = Take out of the work
answer-move-to-trash = Move to trash
removed-meanwhile = Removed in the meantime
removed-meanwhile-told-unnamed = Someone else removed “{ $section }”. Your scene is now among the scenes not in the work.
removed-meanwhile-told = Someone else removed “{ $section }”. Your scene “{ $scene }” is now among the scenes not in the work.
place-gone = Its place is gone
place-gone-scene = Someone else removed the place your new scene was going to. It begins “{ $begins }”.
place-gone-section = Someone else removed the item your new section “{ $section }” was going to follow.
renamed-meanwhile-heading-told = While you were editing this heading, someone else renamed it to “{ $theirs }”. Yours is “{ $mine }”.
asked-remove-section = Remove this section?
asked-remove-section-told = Its scenes are taken out of the work, but not deleted. You will find them among the scenes not in the work. Sections inside it move up a level.
asked-remove-chosen = Remove what is chosen?
chosen-scenes =
    { $scenes ->
        [one] { $scenes } scene is chosen.
       *[other] { $scenes } scenes are chosen.
    }
chosen-sections =
    { $sections ->
        [one] { $sections } section is chosen.
       *[other] { $sections } sections are chosen.
    }
chosen-both =
    { $scenes ->
        [one] { $scenes } scene
       *[other] { $scenes } scenes
    } and { $sections ->
        [one] { $sections } section
       *[other] { $sections } sections
    } are chosen.
chosen-whole = Each section is removed together with the sections inside it and all their scenes.
chosen-ways-work = If you take them out of the work, the scenes move to the scenes not in the work. If you move them to the trash, you can restore them there for 30 days.
chosen-ways-loose = If you move them to the trash, you can restore them there for 30 days.
placing = Bring into the work
placing-told-unnamed = The scene goes at the end of the section you choose.
placing-told = “{ $scene }” goes at the end of the section you choose.
placing-sections = Sections of the work
bring-back = Bring back a scene
looking = Looking…
bring-back-none = Every scene is in the work already.
bring-back-told = These scenes are not in the work. The one you choose goes in where you clicked.
bring-back-find = Find a scene
bring-back-no-match = No scene matches.

contents-unfold-all = Unfold all
contents-fold-all = Fold all
contents-not-done = { $count ->
        [one] 1 comment not done
       *[other] { $count } comments not done
    }
contents-unfold = Unfold { $section }
reading-reading = Reading
reading-live = The work as it is now
reading-live-mark = Live
reading-what-to-read = What to read
reading-copies = Reading copies · { $count }
reading-no-copies = No reading copies yet.
reading-copy = Reading copy
copy-by-you = You
copy-by-a-former-member = A former member
comments = Comments
comments-nothing-yet = Nothing said about this copy yet.
comments-nobody-reads = Nobody reads this copy yet
comments-nobody-reads-comment-first = Before you share it, you can leave comments for your readers. Explain a choice or ask for close feedback. Select a passage, choose Comment, then The readers.
comments-your-drafts = Your drafts · { $count }
comments-your-drafts-named = Your drafts
comments-drafts-only-you = only you see these
comments-delete = Delete
comments-delete-draft = Delete this draft
comments-on-section = On “{ $section }”
comments-on-scene = On a scene in “{ $section }”
comments-on-whole = On the whole copy
comments-quote = “{ $quote }”
comments-show-in-the-text = Show it in the text
comments-comment-on-whole = Comment on the whole copy
comments-comment-on-section = Comment on “{ $section }”
comments-comment-on-this-scene = Comment on this scene
comments-comment-on-passage = Comment
comments-new-draft = A new draft
comments-comment = Comment
comments-new-comment = A new comment
comments-not-kept = Your comment was not kept. Try again.
comments-seen-by = Seen by
comments-seen-by-anyone = Anyone
comments-seen-by-members = The members
comments-seen-by-readers = The readers
comments-seen-by-you-and-the-authors = You and the authors
comments-seen-by-only-me = Only me
comments-seen-by-readers-hint = Every reader of this copy sees it once submitted, guests too. They may reply to it.
comments-seen-by-only-me-hint = Only you see it, even once submitted.
comments-seen-by-held = Someone else replied, so who sees it stays as it is.
comments-your-comment = Your comment
comments-your-comment-placeholder = What do you think?
comments-save-draft = Save the draft
comments-change = Change
comments-change-draft = Change this draft
comments-submit = { $count ->
        [one] Submit 1 comment
       *[other] Submit { $count } comments
    }
comments-submit-hint = Once submitted, everyone in the project sees them.
comments-submit-hint-readers = Once submitted, the members see them. Every reader of this copy sees those for the readers, guests too.
comments-reply-read-by-the-guest = { $guest } is a guest and reads your reply too.
comments-reply-reaches-guests-named = Guests reading this copy see your reply only where you name them with @.
comments-reply-seen-by-authors = Only you and the authors see your reply.
comments-submit-asked = Submit your feedback?
comments-submit-fate = { $count ->
        [one] Once submitted, your comment is visible to everyone in the project. You can still change or delete it afterwards.
       *[other] Once submitted, your { $count } comments are visible to everyone in the project. You can still change or delete them afterwards.
    }
comments-submit-fate-readers = { $count ->
        [one] Every reader of this copy sees your comment for the readers, guests too.
       *[other] Every reader of this copy sees your { $count } comments for the readers, guests too.
    }
comments-submit-fate-only-me = { $count ->
        [one] Only you see your comment marked Only me, even once submitted.
       *[other] Only you see your { $count } comments marked Only me, even once submitted.
    }
comments-submit-cancel = Not yet
comments-given = Comments · { $count }
comments-given-named = Comments given
comments-showing = Show
comments-not-done = Not done · { $count }
comments-done = Done · { $count }
comments-by-reader = By reader
comments-none-not-done = Nothing left to do.
comments-none-done = Nothing marked done yet.
comments-you = You
comments-by-a-former-member = A former member
comments-erased = Comment deleted
comments-erased-writer = Deleted
comments-guest = Guest
comments-giver-guest = { $name } (guest)
comments-edited = edited
comments-mark-done = Done
comments-marked-done = Done
comments-none-on-scene = No feedback on this scene yet.
comments-on-the-scene = On the whole scene
comments-none-on-section = No feedback on this section yet.
comments-on-the-section = On the whole section
comments-flag = { $count ->
        [one] 1 comment not done on this scene
       *[other] { $count } comments not done on this scene
    }
comments-flag-section = { $count ->
        [one] 1 comment not done on this section
       *[other] { $count } comments not done on this section
    }
comments-marks = Comments in the text
comments-marks-hide = Hide comments in the text
comments-marks-show = Show comments in the text
comments-open-in-copy = Open in the copy
comments-show-done = Show done · { $count }
comments-filter-pending = Pending
comments-filter-done = Done
comments-filter-all = All
comments-newest-first = Newest first
comments-oldest-first = Oldest first
comments-about = About
comments-about-anything = Anything
comments-about-copies = Reading copies
comments-by = By
comments-by-everyone = Everyone
comments-in-copy = in “{ $copy }”
comments-kind-text = Text
comments-whole-work = The whole work
comments-none-yet = No comments yet. Ask your test readers to comment on a reading copy.
comments-to-reading = To the reading view
comments-show-more = Show more
comments-pending-tab = { $count ->
        [one] 1 comment pending
       *[other] { $count } comments pending
    }
comments-given-since = { $count ->
        [one] One new comment · Show it
       *[other] { $count } new comments · Show them
    }
comments-hide-done = Hide done
comments-mark-done-title = Mark as done
mark-card = Comments on these words
mark-card-replies = { $count ->
        [one] 1 reply
       *[other] { $count } replies
    }
mark-card-done = done
mark-card-more = { $count ->
        [one] 1 more on these words
       *[other] { $count } more on these words
    }
mark-card-open = Open in the column
mark-card-in-copy = In “{ $copy }”
mark-card-inspector = Show in the inspector
comments-mark-not-done-title = Mark as not done
comments-change-comment = Change this comment
comments-delete-comment = Delete this comment
comments-delete-yours-asked = Delete your comment for good?
comments-piece = Comment
comments-all = All comments
comments-piece-not-there = This comment is not there, or not any more.
comments-on-its-page = This comment on a page of its own, to link to
comments-open-page = Open on a page of its own
comments-copy-link = Copy link
comments-mention-someone = Mention someone
comments-replies-named = Replies
comments-replies = { $count ->
        [one] 1 reply
       *[other] { $count } replies
    }
comments-hide-replies = Hide replies
comments-reply = Reply
comments-reply-to-comment = Reply to this comment
comments-reply-to-reply = Reply to this reply
comments-send-reply = Send reply
comments-save-reply = Save the reply
comments-change-reply = Change this reply
comments-delete-reply = Delete this reply
comments-delete-reply-asked = Delete your reply for good?
comments-delete-theirs-asked = Delete this comment by { $who } for good?
comments-delete-erased-asked = Remove this deleted comment for good?
comments-delete-theirs-fate = It is gone for everyone, and cannot be brought back.
comments-delete-keep = Keep it
comments-delete-for-good = Delete for good
comment-on-live = Your comment goes into a reading copy
comment-on-live-why = The live work keeps changing, so comments are kept in a reading copy: the whole work, frozen as it is right now. Everyone in the project finds it among the copies, and you move into it. Your comment starts as a draft only you see; submit it, with any others, when you are ready.
comment-on-live-name = Name of the copy
comment-on-live-open = Open for feedback
comment-on-live-open-until = 30 days, until { $day }
comment-on-live-deleted = Deleted with its comments
comment-on-live-deleted-on = after 90 days, on { $day }
comment-on-live-later = You can rename the copy and extend both dates later.
comment-on-live-make = Make the copy and keep the draft
comment-on-live-passage-changed = The scene changed before the copy was made, so your draft is about the whole scene. Select the passage again to comment on it.
copy-extent-work = the whole work
copy-extent-sections = { $count ->
        [one] one section
       *[other] { $count } sections
    }
copy-extent-scenes = { $count ->
        [one] one scene
       *[other] { $count } scenes
    }
copy-open-until = Open until { $day }
copy-open-no-end = Open, no end
copy-closed-since = Closed { $day }
copy-deleted-on = Deleted { $day }
copy-kept = Kept for good
copy-not-done = { $count ->
        [one] 1 not done
       *[other] { $count } not done
    }
copy-your-drafts = { $count ->
        [one] 1 draft of yours
       *[other] { $count } drafts of yours
    }
copy-line-frozen = Frozen { $day }
copy-line-open-until = open until { $day }
copy-line-open-no-end = open with no end
copy-line-closed = closed since { $day }
copy-line-deleted = deleted on { $day }
copy-line-kept = kept for good
copy-tools = More about this copy
reading-set-up = How the text reads
reading-text-size = Text size
reading-text-size-small = Small
reading-text-size-medium = Medium
reading-text-size-large = Large
reading-text-size-larger = Larger
reading-font = Font
reading-font-sans = Sans
reading-font-serif = Serif
reading-line-width = Line width
reading-line-width-narrow = Narrow
reading-line-width-medium = Medium
reading-line-width-wide = Wide
reading-line-spacing = Line spacing
reading-line-spacing-tight = Tight
reading-line-spacing-normal = Normal
reading-line-spacing-loose = Loose
reading-set-up-reset = Back to the defaults
reading-back = Back where you left off.
reading-back-in = Back where you left off, in “{ $section }”.
reading-from-the-beginning = Start at the beginning
copy-read-percent = { $percent }% read
copy-read-to-the-end = Read to the end
copy-mark-read = Mark as read
copy-mark-not-read = Mark as not read
copy-rename = Rename…
copy-delete = Delete…
copy-rename-title = Rename the copy
copy-rename-confirm = Rename
copy-extend = Extend dates…
copy-extend-title = Extend the dates
copy-extend-confirm = Extend
extend-as-is = As it is
extend-7 = 7 days more
extend-30 = 30 days more
extend-90 = 90 days more
extend-365 = A year more
copy-delete-title = Delete the copy?
copy-delete-told = “{ $name }” is deleted for good, with all its comments. This cannot be undone.
copy-delete-confirm = Delete for good
share-copy = Share a reading copy
share-copy-intro = The copy shows the work as it is now. What you change afterwards does not go into it.
share-what = What to share
share-whole = The whole work
share-sections = Sections in a row
share-sections-chosen = { $count ->
        [one] One section chosen. Ticking one further away takes in the ones between.
       *[other] { $count } sections chosen. Ticking one further away takes in the ones between.
    }
share-sections-none = Tick the sections to share.
share-scenes = Scenes in a row
share-scenes-chosen = { $count ->
        [one] One scene chosen. Ticking one further away takes in the ones between.
       *[other] { $count } scenes chosen. Ticking one further away takes in the ones between.
    }
share-scenes-none = Tick the scenes to share.
share-name = Name of the copy
share-name-default = Reading copy, { $day }
share-open = Open for feedback
share-open-7 = 7 days
share-open-30 = 30 days
share-open-90 = 3 months
share-open-no-end = No end
share-open-until = Until…
share-open-on = Open until
share-open-hint = Until { $day }. Its readers can read and comment until then.
share-open-hint-no-end = With no end. Its readers can read and comment as long as it is kept.
share-kept = Deleted with its comments
share-kept-90 = After 90 days
share-kept-365 = After a year
share-kept-ever = Keep for good
share-kept-until = On…
share-kept-on = Deleted on
share-kept-hint = On { $day }. Members can read it and its comments until then.
share-kept-hint-ever = Kept for good, with its comments.
share-cancel = Cancel
share-make = Make the copy
share-step-what = What you share
share-step-how-long = How long
share-step-who = Who reads it
share-whole-hint = Everything in the work, as it is now
share-sections-hint = From one section to another
share-scenes-hint = From one scene to another
share-summary-sections = { $count ->
        [one] 1 section
       *[other] { $count } sections
    }
share-summary-scenes = { $count ->
        [one] 1 scene
       *[other] { $count } scenes
    }
share-summary = What you chose
share-row-what = Shared
share-row-open = Open until
share-row-open-no-end = no end
share-row-kept = Deleted on
share-row-kept-ever = never, kept for good
share-row-change = Change
share-known-accounts = Known guests with an account
share-no-mail-addresses = This instance sends no mail, so addresses cannot be invited. Pick a known guest by name instead.
share-make-and-invite = Make the copy and invite { $count }
share-make-and-invite-nobody-yet = Make the copy and invite
share-then = What happens once it is made
share-now = Share it with readers now
share-now-hint = Everyone you name gets their own link. It comes by mail, or as a notice if they have an account.
share-now-hint-no-mail = This instance sends no mail. You can only pick known guests with an account. They get a notice.
share-now-unreachable = This instance sends no mail and no known guest has an account. Nobody can be invited yet.
share-only-make = Only make it, I want to comment first
share-only-make-hint = Nobody is invited yet. Share the copy from its menu when your comments are done.
share-made-invited = { $count ->
        [one] The copy is made and 1 person is invited.
       *[other] The copy is made and { $count } people are invited.
    }
share-made-not-invited = The copy is made, but the invitations did not go out. Invite them from the copy’s menu.
this-section = This section
inspector-nothing-yet = Put the cursor in a scene or a heading to see it here.
inspector-section-removed = This section was removed.
pinned-ideas = Pinned ideas
pinned-none = No ideas pinned here.
pin-an-idea = Pin an idea
section-unpin = Unpin { $idea }
drawn-from = Drawn from
drawn-from-none = No ideas linked yet.
link-an-idea = Link an idea
unlink-idea = Unlink { $idea }
pin-ideas = Pin ideas
ideas-to-pin = Ideas to pin
every-idea-pinned = Every idea in this project is already pinned in the outline.
pin-ideas-confirm =
    { $count ->
        [0] Pin
        [1] Pin
       *[other] Pin { $count }
    }
link-ideas = Link ideas
ideas-to-link = Ideas to link
every-idea-linked = Every idea in this project is already linked.
link-ideas-confirm =
    { $count ->
        [0] Link
        [1] Link
       *[other] Link { $count }
    }
find-an-idea = Find an idea
no-idea-matches = No idea matches.

refusals = Changes that could not be applied
refusals-told = These changes were saved, but not every part of Weaveling received them. Fix the cause and try again, or acknowledge them to silence the alarm. A change whose list was rebuilt since can be removed. The list already holds it.
refusals-none = Nothing is left to look at.
refusals-list = Refused changes
close = Close
dialog-close = Close dialog
refusal-wordless = A change did not reach every part of Weaveling.
refusal-given-up = Given up on { $when }
refusal-details = Details
refusal-listener = Listener
refusal-message = Message
refusal-attempts = Attempts
refusal-reason = Reason
refusal-retry = Try again
refusal-too-old = This change is more than 30 days old and is not tried again, because what it was about may no longer exist. Acknowledge it to silence the alarm.
refusal-acknowledge = Acknowledge
alarm-note = Some changes could not be applied.
alarm-show = Show
rebuilds = Rebuilds
rebuilds-told = Lists are kept from what happened. When a list changes its shape, it is rebuilt from the start. It stays usable meanwhile.
rebuilds-none = No list is known yet.
rebuilds-running = { $count ->
    [one] Rebuilding { $count } list
   *[other] Rebuilding { $count } lists
}
rebuilds-all-up-to-date = { $count ->
    [one] The one list is up to date. Nothing is being rebuilt.
   *[other] All { $count } lists are up to date. Nothing is being rebuilt.
}
rebuilds-more-up-to-date = { $count ->
    [one] { $count } more list is up to date
   *[other] { $count } more lists are up to date
}
rebuilds-show-them = Show them
rebuilds-hide-them = Hide them
rebuild = Rebuild
rebuild-shape = Shape { $shape }
rebuild-shape-changing = Shape { $kept } → { $wanted }
rebuild-running = Running
rebuild-stuck = Stuck. Nothing moved for 10 minutes.
rebuild-waiting = Waiting for { $owner } to send everything again
rebuild-failures = { $count ->
    [one] Done with { $count } failure
   *[other] Done with { $count } failures
}
rebuild-up-to-date = Up to date
rebuild-started-automatically = started automatically on { $when }, as this version has shape { $shape }
rebuild-started-by-you = started by you on { $when }
rebuild-started-by-operator = started by an operator on { $when }
rebuild-progress = { $done } of about { $about }
rebuild-left = { $minutes ->
    [one] About a minute left
   *[other] About { $minutes } minutes left
}
rebuild-failed = { $count ->
    [one] { $count } entry could not be rebuilt
   *[other] { $count } entries could not be rebuilt
}
rebuilds-feature-projects = Projects
rebuilds-feature-scenes = Scenes
rebuilds-feature-ideas = Ideas
rebuilds-feature-boards = Boards
rebuilds-feature-outline = Outlines
rebuilds-feature-readings = Reading copies
rebuilds-feature-comments = Feedback
rebuilds-feature-guests = Guests
rebuilds-feature-invitations = Invitations
rebuilds-feature-assets = Images
rebuilds-feature-blocks = Blocks
rebuilds-feature-notifications = Notifications
rebuilds-feature-members = Members
rebuilds-feature-accounts = Accounts
rebuild-of-project-catalog = The list of projects
rebuild-of-project-restatement = Every project, sent again when asked
rebuild-of-scene-catalog = The list of scenes
rebuild-of-idea-catalog = The list of ideas
rebuild-of-board-catalog = The list of boards
rebuild-of-outline-catalog = The list of outlines
rebuild-of-reading-copy-catalog = The list of reading copies
rebuild-of-comments-catalog = The list of feedback
rebuild-of-watch-catalog = The list of who watches what
rebuild-of-guest-invitation-catalog = The list of invitations for guests
rebuild-of-guest-catalog = The list of guests who joined
rebuild-of-known-project-guest-catalog = The guests each project knows
rebuild-of-guest-project-names = The names of projects kept for guests
rebuild-of-invitation-catalog = The list of invitations
rebuild-of-invitation-project-names = The names of projects kept for invitations
rebuild-of-asset-project-names = The names of projects kept for images
rebuild-of-block-project-names = The names of projects kept for blocks
rebuild-of-notice-catalog = The list of notices
rebuild-of-notification-project-names = The names of projects kept for notifications
rebuild-of-member-catalog = The list of who may work in which project
rebuild-of-member-project-trash = The projects in the trash kept for members
rebuild-of-account-catalog = The list of accounts
rebuild-of-account-project-trash = The projects in the trash kept for accounts
rebuild-waiting-for-projects = Waiting for every project to be sent again
rebuild-started = started on { $when }
toast-later = Later
toast-undo = Undo
toast-open-trash = Open trash
toast-redo = Redo
undone-in-scene = Undone: a change in “{ $scene }”.
undone-in-scene-unnamed = Undone: a change in a scene.
redone-in-scene = Redone: a change in “{ $scene }”.
redone-in-scene-unnamed = Redone: a change in a scene.
undo-scene-gone = That change was in a scene that is gone. So it was not undone.
redo-scene-gone = That change was in a scene that is gone. So it was not redone.
undone-moved = { $shape ->
    [named] Undone: moved “{ $scene }”.
    [unnamed] Undone: moved a scene.
   *[several] Undone: moved { $count } scenes.
}
redone-moved = { $shape ->
    [named] Redone: moved “{ $scene }”.
    [unnamed] Redone: moved a scene.
   *[several] Redone: moved { $count } scenes.
}
undo-moved-since = { $shape ->
    [named] “{ $scene }” was moved since. So that step was not undone.
    [unnamed] The scene was moved since. So that step was not undone.
   *[several] The scenes were moved since. So that step was not undone.
}
redo-moved-since = { $shape ->
    [named] “{ $scene }” was moved since. So that step was not redone.
    [unnamed] The scene was moved since. So that step was not redone.
   *[several] The scenes were moved since. So that step was not redone.
}
undone-section = { $kind ->
    [added] Undone: added “{ $section }”.
    [nested] Undone: nested “{ $section }”.
    [lifted] Undone: lifted “{ $section }”.
   *[renamed] Undone: renamed back to “{ $section }”.
}
redone-section = { $kind ->
    [added] Redone: added “{ $section }”.
    [nested] Redone: nested “{ $section }”.
    [lifted] Redone: lifted “{ $section }”.
   *[renamed] Redone: renamed to “{ $section }”.
}
undo-section-since = { $kind ->
    [filled] Something was put into “{ $section }” since. So that step was not undone.
    [renamed] “{ $section }” was renamed since. So that step was not undone.
   *[moved] “{ $section }” was moved since. So that step was not undone.
}
redo-section-since = { $kind ->
    [renamed] “{ $section }” was renamed since. So that step was not redone.
   *[moved] “{ $section }” was moved since. So that step was not redone.
}
undo-section-gone = That change was in a section that is gone. So it was not undone.
redo-section-gone = That change was in a section that is gone. So it was not redone.
redo-added-since = Its place in the work is gone. So that step was not redone.
undone-removed = { $shape ->
    [named] Undone: removed “{ $section }”.
    [sections] Undone: removed { $count } sections.
   *[chosen] Undone: removed what was chosen.
}
redone-removed = { $shape ->
    [named] Redone: removed “{ $section }”.
    [sections] Redone: removed { $count } sections.
   *[chosen] Redone: removed what was chosen.
}
undo-removed-since = Something there was changed since. So that step was not undone.
redo-removed-since = Something there was changed since. So that step was not redone.
undone-trashed = { $shape ->
    [named] Undone: deleted “{ $scene }”.
    [unnamed] Undone: deleted a scene.
   *[several] Undone: deleted { $count } scenes.
}
redone-trashed = { $shape ->
    [named] Redone: deleted “{ $scene }”.
    [unnamed] Redone: deleted a scene.
   *[several] Redone: deleted { $count } scenes.
}
undo-trashed-since = { $shape ->
    [named] “{ $scene }” is no longer in the trash. So that step was not undone.
    [unnamed] The scene is no longer in the trash. So that step was not undone.
   *[several] The scenes are no longer in the trash. So that step was not undone.
}
redo-trashed-since = { $shape ->
    [named] “{ $scene }” was deleted since. So that step was not redone.
    [unnamed] The scene was deleted since. So that step was not redone.
   *[several] The scenes were deleted since. So that step was not redone.
}
scene-trashed = “{ $scene }” went into the trash. You can restore it there for 30 days.
scene-trashed-unnamed = The scene went into the trash. You can restore it there for 30 days.
scene-being-written = { $who } is writing in this scene right now. You can delete it afterwards.
scene-being-written-unnamed = Someone else is writing in this scene right now. You can delete it afterwards.
idea-delete = Delete idea
comments-trashed = The comment went into the trash. You can restore it there for 30 days.
comments-reply-trashed = The reply went into the trash. You can restore it there for 30 days.
comments-restore-refused = The comment could not be brought back. Restore it from the trash.
idea-trashed = “{ $idea }” went into the trash. You can restore it there for 30 days.
idea-trashed-unnamed = The idea went into the trash. You can restore it there for 30 days.
scenes-trashed = { $count ->
        [one] 1 scene went into the trash. You can restore it there for 30 days.
       *[other] { $count } scenes went into the trash. You can restore them there for 30 days.
    }
updated-note = Weaveling was updated.
updated-reload = Reload
updated-view-hint = This tab still runs the version before. Reload the page to open this view.
refusals-refused-by = Refused by
refusals-every-listener = All listeners · { $count }
refusals-shown = Which to show
refusals-not-acknowledged = Not acknowledged
refusals-all = All
refusals-matching = { $count } refused in all.
refusals-matching-by = { $count } refused by { $listener }.
refusals-too-old = { $count ->
        [one] One of them is too old to try again.
       *[other] { $count } of them are too old to try again.
    }
refusals-try-all = Try all { $count } again
refusals-showing = Showing { $shown } of { $count }
refusals-more = Show 20 more
refusals-settled = { $count ->
    [one] { $count } is no longer needed.
   *[other] { $count } are no longer needed.
}
refusals-settled-why = Their list was rebuilt since they were given up. It already holds these changes, so removing them is safe.
refusals-let-go-all = Remove all { $count }
refusal-rebuilt-since = the list was rebuilt since and holds this change
refusal-let-go = Remove
refusals-try-all-asked = { $count ->
        [one] Try one change again?
       *[other] Try { $count } changes again?
    }
refusals-try-all-by = They go back to { $listener }, oldest first. Any it refuses again comes back here after five more tries.
refusals-try-all-each = Each goes back to the listener that refused it, oldest first. Any refused again comes back here after five more tries.
refusals-try-all-too-old = { $count ->
        [one] One is too old to try again. It stays in the list until you acknowledge it.
       *[other] { $count } are too old to try again. They stay in the list until you acknowledge them.
    }
refusal-by-accept-taken-up-invitation = Someone accepted an invitation, but it still shows as open. Nobody was added to the project it invited into.
refusal-by-accounts-remember-trashed-projects = The accounts feature did not learn that a project was put in the trash, restored or deleted. Someone may accept an invitation into the project while it is in the trash. Or an invitation may not work after the project was restored.
refusal-by-appearances-remember-roles = A change to a project's members did not reach the appearances feature. The wrong people may be shown where the project's ideas appear.
refusal-by-appearances-remember-standing = The appearances feature did not learn that a project was started, put in the trash, restored or deleted. Where its ideas appear may be shown while it is in the trash, or not shown after it was restored.
refusal-by-assets-let-guests-see = A guest who joined did not reach the assets feature. They cannot see the images of the reading copy they joined.
refusal-by-assets-remember-operators = A change to who is an operator of this Weaveling instance did not reach the assets feature. Someone who is no longer an operator may still set storage limits. Or a new operator may not be able to set them.
refusal-by-keep-refusals = A refused change could not be kept here. It is tried again until it is.
refusal-by-refusals-remember-operators = A change to who is an operator of this Weaveling instance did not reach the part for refused changes. Someone who is no longer an operator may still see them. Or a new operator may not see them.
refusal-by-refusals-remember-rebuilds = A finished rebuild of a list did not reach the part for refused changes. Changes the rebuild made needless are not shown as settled, so they cannot be removed.
refusal-by-keep-list-rebuilds = How the rebuild of a list stands could not be kept here. Rebuilds may show an old state for the list until it changes again. Try it again.
refusal-by-rebuilds-remember-operators = A change to who is an operator of this Weaveling instance did not reach the part for rebuilt lists. Someone who is no longer an operator may still see them. Or a new operator may not see them.
refusal-by-assets-remember-people = An account's sign-up or deletion did not reach the assets feature. The storage overview may not show the account's name and address, or may still show a deleted account.
refusal-by-assets-remember-pictures = An account's new picture, or its removal, did not reach the assets feature. The image may still be protected from deletion, or not be deleted although that was asked for.
refusal-by-assets-remember-project-names = A project's new name or its deletion did not reach the assets feature. The storage overview may show an old name, or still show a deleted project.
refusal-by-assets-remember-reading-copy-images = Which images a reading copy shows did not reach the assets feature. An image may still be protected from deletion although no copy shows it, or not be protected although a copy shows it.
refusal-by-assets-remember-roles = A change to a project's members did not reach the assets feature. The wrong people may be able to see or upload the project's images. The same goes for seeing an account's own images.
refusal-by-assets-remember-scene-images = Which images a scene shows did not reach the assets feature. An image may still be protected from deletion although no scene shows it, or not be protected although a scene shows it.
refusal-by-assets-remember-standing = The assets feature did not learn that a project was started, put in the trash, restored or deleted. Its images may be shown while it is in the trash, or not shown after it was restored.
refusal-by-assets-sweep-deleted-owner = The images of a deleted project or account were not deleted. They still take up storage.
refusal-by-blocks-block-projects-for-addresses = An address asked a project not to invite it again, and the blocks feature did not hear it. The project may invite that address again.
refusal-by-blocks-forget-deleted-accounts = An account's deletion did not reach the blocks feature. Its blocks keep its id, and its address's digest stays known.
refusal-by-blocks-remember-account-addresses = An account signed up, and the blocks feature did not learn its address. What its address blocked stays the address's, still keeping its projects out, but the account does not find it under Blocked.
refusal-by-blocks-remember-projects = A project's start, new name or deletion did not reach the blocks feature. The project may not be blocked yet, may show an old name among the blocks, or may still be blocked after it was deleted.
refusal-by-boards-remember-deleted-projects = The boards feature did not learn that a project was deleted. So a board could still be opened for that project.
refusal-by-boards-remember-projects-of-ideas = The boards feature did not learn which project a new idea belongs to. So a board of a different project could pin this idea.
refusal-by-boards-remember-roles = A change to a project's members did not reach the boards feature. The wrong people may be able to see the project's boards or pin ideas to them.
refusal-by-boards-remember-standing = The boards feature did not learn that a project was started, put in the trash, restored or deleted. Its boards may be shown or changed while it is in the trash, or not after it was restored.
refusal-by-broadcast-board-changes = A change was not sent to the people who have it open.
refusal-by-broadcast-idea-changes = A change to an idea was not sent to the people who have its project open.
refusal-by-broadcast-membership-changes = A change was not sent to the people who have it open.
refusal-by-broadcast-outline-changes = A change was not sent to the people who have it open.
refusal-by-broadcast-project-changes = A change was not sent to the people who have it open.
refusal-by-catalogue-account = A change to an account did not reach the list of accounts.
refusal-by-catalogue-board = A board did not reach the list of boards.
refusal-by-catalogue-comments = A piece of feedback was written, changed, deleted or erased, but the lists of feedback do not show it.
refusal-by-catalogue-guest = A guest joined, their own link was sent again, they were renamed, shut out or let back in, but the list of the guests who joined does not show it. They may not get in through their own link, the old one may still let them in, they are listed under the name before, or listed as let in or shut out when they no longer are.
refusal-by-catalogue-guest-invitation = An invitation for guests was issued, joined or withdrawn, but the list of a copy's invitations does not show it.
refusal-by-catalogue-idea = A change to an idea did not reach the list of ideas.
refusal-by-catalogue-invitation = A change to an invitation did not reach the operators' list of invitations.
refusal-by-catalogue-known-project-guest = Someone a project knows as its guest joined, consented, was contacted or renamed, left or was forgotten, but the list of the project's known guests does not show it. They may be listed under an old name, in the wrong order, or forgotten too early or too late.
refusal-by-catalogue-members = A change to a project's members did not reach the list of who may work in which project.
refusal-by-catalogue-notice = A notice noted, dismissed or tried by a channel did not reach the account's list of notices.
refusal-by-catalogue-outline = An outline did not reach the list of outlines.
refusal-by-catalogue-project = A change to a project did not reach your list of projects.
refusal-by-catalogue-reading-copy = A reading copy did not reach the list of a project's copies. It may be missing from the list, show an old name or old dates, or stay listed after it was deleted.
refusal-by-catalogue-scene = A scene's name in the outline was not updated.
refusal-by-start-project-rebuilds = A rebuild of the lists that show details of projects was asked for, but did not start. Try it again.
refusal-by-start-scene-rebuilds = A rebuild of a list of scenes was asked for, but did not start. Try it again.
refusal-by-start-idea-rebuilds = A rebuild of the list of ideas was asked for, but did not start. Try it again.
refusal-by-start-board-rebuilds = A rebuild of the list of boards was asked for, but did not start. Try it again.
refusal-by-start-outline-rebuilds = A rebuild of the list of outlines was asked for, but did not start. Try it again.
refusal-by-start-reading-rebuilds = A rebuild of the list of reading copies was asked for, but did not start. Try it again.
refusal-by-start-comments-rebuilds = A rebuild of the lists of feedback and of who watches what was asked for, but did not start. Try it again.
refusal-by-start-guest-rebuilds = A rebuild of a list of the guests feature was asked for, but did not start. Try it again.
refusal-by-finish-guest-rebuilds = Every project was sent again, but the guests feature's list of project names was not marked as rebuilt. Try it again.
refusal-by-start-invitation-rebuilds = A rebuild of a list of the invitations feature was asked for, but did not start. Try it again.
refusal-by-finish-invitation-rebuilds = Every project was sent again, but the invitations feature's list of project names was not marked as rebuilt. Try it again.
refusal-by-start-asset-rebuilds = A rebuild of the assets feature's list of project names was asked for, but did not start. Try it again.
refusal-by-finish-asset-rebuilds = Every project was sent again, but the assets feature's list of project names was not marked as rebuilt. Try it again.
refusal-by-start-block-rebuilds = A rebuild of the blocks feature's list of project names was asked for, but did not start. Try it again.
refusal-by-finish-block-rebuilds = Every project was sent again, but the blocks feature's list of project names was not marked as rebuilt. Try it again.
refusal-by-start-notification-rebuilds = A rebuild of a list of the notifications feature was asked for, but did not start. Try it again.
refusal-by-finish-notification-rebuilds = Every project was sent again, but the notifications feature's list of project names was not marked as rebuilt. Try it again.
refusal-by-start-member-rebuilds = A rebuild of a list of the members feature was asked for, but did not start. Try it again.
refusal-by-finish-member-rebuilds = Every project was sent again, but the members feature's list of projects in the trash was not marked as rebuilt. Try it again.
refusal-by-start-account-rebuilds = A rebuild of a list of the accounts feature was asked for, but did not start. Try it again.
refusal-by-finish-account-rebuilds = Every project was sent again, but the accounts feature's list of projects in the trash was not marked as rebuilt. Try it again.
refusal-by-catalogue-watches = Someone started or stopped watching, but the list of who watches what does not show it.
refusal-by-decline-invitation = An invitation was declined, but it still shows as open. It was either turned down by the invited person, or no longer needed because the address already has an account.
refusal-by-delete-abandoned-project = A project has no members left, because its last member's account was deleted. But the project was not deleted. It and its content stay stored, although nobody can use them.
refusal-by-delete-reading-copies-of-deleted-project = The reading copies of a deleted project were not deleted. They stay stored until each one's day of deletion, or for good.
refusal-by-delete-scenes-of-deleted-project = The scenes of a deleted project were not removed. New scenes may still be created in that project.
refusal-by-detach-deleted-scene = A deleted scene could not be taken out of the outline.
refusal-by-detach-deleted-idea = A deleted idea could not be taken out of the outline.
refusal-by-detach-everywhere = A deleted idea or a deleted scene could not be taken out of the outline.
refusal-by-detach-gone-attachments = A deleted idea or a deleted scene could not be taken out of the outline.
refusal-by-disband-members-of-deleted-project = The members of a deleted project were not removed from it. Its owners may still invite people into it.
refusal-by-discard-boards-of-deleted-project = The board of a deleted project was not removed.
refusal-by-delete-ideas-of-deleted-project = The ideas of a deleted project were not removed.
refusal-by-discard-outlines-of-deleted-project = The outline of a deleted project was not removed.
refusal-by-comments-drop-drafts-of-deleted-account = The drafts of a deleted account were not dropped. Their words stay stored, though nobody can submit or find them any more.
refusal-by-comments-drop-drafts-of-guests-gone = A guest's shut-out settled, or they were forgotten, but the feedback was not told. The drafts they left on the copy they joined are kept, though nobody will ever see them.
refusal-by-comments-erase-comments-of-deleted-account = A deleted account's holder asked for their comments to be deleted, but they were not. What they gave still says what they wrote, without their name.
refusal-by-comments-erase-comments-of-guests-forgotten = A guest was forgotten asking for their comments to be deleted, but the feedback was not told. What they gave still says what they wrote, without their name.
refusal-by-comments-erase-orphaned = A piece of feedback about a deleted copy or comment was not erased. Its words stay stored, though nobody can find it any more.
refusal-by-comments-settle-left-by-writer-gone = A piece of feedback by someone who has left was not settled as they asked. Its words or their name may still be stored.
refusal-by-comments-let-guests-in = A guest who joined did not reach the feedback feature. They may give no feedback on the reading copy they joined.
refusal-by-comments-remember-account-names = An account's sign-up or deletion did not reach the feedback feature. Its feedback may name nobody who gave it, or still name a deleted account.
refusal-by-comments-keep-outlines = A work's outline did not reach the comments feature. The Comments view may narrow a section to what it held before.
refusal-by-comments-remember-guest-names = A guest who joined, was renamed or was forgotten did not reach the feedback feature. Their feedback is named by no name, by the name before, or still by the name of a guest forgotten.
refusal-by-comments-remember-known-project-guests = Whom a project knows as its guest joined, consented, left or was forgotten, but the feedback feature was not told. A guest may be offered to mention though they withdrew their consent, or not offered though they gave it.
refusal-by-comments-remember-reading-copies = A reading copy made, extended or deleted did not reach the feedback feature. Its feedback may be missing from its project's feedback, may still be given after the copy closed, or refused while it is open.
refusal-by-comments-remember-roles = A change to a project's members did not reach the feedback feature. The wrong people may see the project's feedback, mark it done or delete it.
refusal-by-comments-remember-standing = The feedback feature did not learn that a project was started, put in the trash, restored or deleted. Its feedback may be shown while it is in the trash, or not shown after it was restored.
refusal-by-comments-stop-watching-deleted-threads = A comment was deleted, but some still watch its thread, though nothing more is told of it.
refusal-by-comments-stop-watching-of-members-gone = A member left a project or was removed, but still watches its reading copies.
refusal-by-comments-sweep-deleted-reading-copy = The feedback of a deleted reading copy was not deleted. Its words stay stored, though nobody can find them any more.
refusal-by-comments-watch-reading-copies-made = A reading copy was made, but whoever made it does not watch it, and is not told of the feedback given on it.
refusal-by-comments-watch-threads-written-in = A comment or a reply was given, but whoever gave it does not watch its thread, and is not told of the replies on it.
refusal-by-follow-assets-for-appearances = The appearances feature did not learn of an uploaded or deleted asset. So where it appears may be shown wrongly.
refusal-by-forget-appearances-of-deleted-project = The places where the ideas of a deleted project appeared were not removed. They are still stored.
refusal-by-forget-appearances-of-deleted-idea = A deleted idea is still listed where it appeared.
refusal-by-forget-blocks-of-the-gone = The blocks of a deleted project or a deleted account were not forgotten. They stay listed, and keep the account's id.
refusal-by-forget-notices-of-deleted-account = The notices of a deleted account were not deleted. They and the account's name stay stored until the notices are deleted for being old.
refusal-by-forget-notices-of-deleted-comments = The notices about a deleted or erased comment were not deleted. They stay in the bell until they are dismissed or deleted for being old.
refusal-by-forget-notices-of-ended-guest-invitation = The notices about a link that was used, withdrawn or deleted were not deleted. They stay in the bell until they are dismissed or deleted for being old.
refusal-by-forget-notices-of-ended-invitation = The notices about an invitation that was taken up, withdrawn, declined or retired were not deleted. They stay until they are dismissed or deleted for being old.
refusal-by-forget-notices-of-forgotten-guest = A guest asked to be forgotten, but the notices kept for them were not deleted. They are deleted once they are old.
refusal-by-found-members-of-started-project = The person who started a project was not made its owner. They may not be able to reach the project.
refusal-by-guests-contact-known-project-guests = An address was invited, but the project's known guest at it was not marked as contacted. They may be forgotten too early.
refusal-by-guests-remember-account-names = An account's sign-up or deletion did not reach the guests feature. Its links may tell nobody as who shares them, or still name a deleted account.
refusal-by-guests-remember-mail-blocks = A block made, lifted or forgotten did not reach the guests feature. An address that blocks mail from the instance may be mailed a guest's own link on joining, or one that allows it again may not be.
refusal-by-guests-remember-project-names = A project's name or its deletion did not reach the guests feature. What is shared with an account may show no name of its work, or an old one.
refusal-by-guests-remember-reading-copies = A reading copy made, renamed, extended or deleted did not reach the guests feature. It may not be shared by links, be shared under an old name or after it closed, or a deleted copy's links may be left behind.
refusal-by-guests-remember-roles = A change to a project's members did not reach the guests feature. The wrong people may see or change the links to the project's reading copies.
refusal-by-guests-remember-standing = The guests feature did not learn that a project was started, put in the trash, restored or deleted. Its reading copies may be shared by links while it is in the trash, or not after it was restored.
refusal-by-guests-rename-known-project-guests = A guest was renamed, but whom their project knows them as was not. The owners and authors find them under the name before among whom they may invite again.
refusal-by-guests-send-pending-invitations = People invited to a reading copy made a moment ago were not invited once the guests feature heard of it. They get no link, and are dropped after an hour.
refusal-by-guests-tell-mentioned-guests = A piece of feedback mentioned guests, but the guests feature did not hear it. They are mailed nothing about it.
refusal-by-guests-withdraw-links-of-members-gone = A member left a project, or was removed from it, but the guests feature was not told. The links they shared to its reading copies still let guests join.
refusal-by-ideas-remember-roles = A change to a project's members did not reach the ideas feature. The wrong people may be able to see, capture or change the project's ideas.
refusal-by-ideas-remember-standing = The ideas feature did not learn that a project was started, put in the trash, restored or deleted. Its ideas may be shown or changed while it is in the trash, or not after it was restored.
refusal-by-index-attachments = A change to an outline was not recorded in the list of what each outline holds.
refusal-by-index-outline-appearances = Where an idea appears in the outline was not updated.
refusal-by-index-pinned-ideas = An idea was pinned to a board or unpinned from it, but this was not recorded in the list of which ideas each board holds.
refusal-by-index-scene-appearances = Where an idea or an asset appears in your scenes was not updated.
refusal-by-invitations-forget-deleted-account = The invitations feature still stores the name and address of a deleted account.
refusal-by-invitations-remember-blocks = A block made, lifted or forgotten did not reach the invitations feature. An account may see an invitation from a project it blocked, or not see one from a project it let in again.
refusal-by-invitations-remember-roles = A change to a project's members did not reach the invitations feature. The wrong people may be able to invite others into the project or see its invitations.
refusal-by-invitations-remember-standing = The invitations feature did not learn that a project was started, put in the trash, restored or deleted. People may invite others into it while it is in the trash, or not be able to after it was restored.
refusal-by-invitations-remember-who-signed-up = The invitations feature did not learn about a new sign-up. Invitations sent to this person's address, or sent by them, cannot show whose they are.
refusal-by-join-by-accepted-invitation = Someone accepted an invitation into a project but was not added to it. They cannot reach the project.
refusal-by-keep-invitation-tickets = A new or changed invitation did not reach the accounts feature. Its link may not let the invited address sign up. Or the link may still work after the invitation was withdrawn or turned down.
refusal-by-keep-word-counts = A scene's word count was not updated.
refusal-by-let-go-of-deleted-account = A deleted account was not removed from its projects. It is still listed as a member, maybe even as a project's last owner. Its name and address are still stored.
refusal-by-let-go-of-deleted-idea-everywhere = A deleted idea could not be taken off a board.
refusal-by-let-go-of-gone-ideas = A deleted idea could not be taken off a board.
refusal-by-list-the-trash = The trash list did not hear that an idea, a scene or a comment was deleted, restored or deleted for good. A project's trash may list the wrong things.
refusal-by-mail-notice = A notice that comes by mail was neither mailed nor recorded as not mailed.
refusal-by-members-remember-trashed-projects = The members feature did not learn that a project was put in the trash or restored. So the rules for who may read and change the project may be wrong.
refusal-by-note-comments-given = Feedback was given on a reading copy, but whoever watches it got no notification about it.
refusal-by-note-guest-mentioned = A guest was mentioned in a comment, but they got no mail about it.
refusal-by-note-invited = An invitation was issued, but its address got no notification about it.
refusal-by-note-mentioned = Someone was mentioned in a comment, but they got no notification about it.
refusal-by-note-role-changed = Someone's role in a project was changed, but they got no notification about it.
refusal-by-note-shared-with-you = Something was shared with an account by its address, but it got no notification about it.
refusal-by-notifications-remember-blocks = A block made, lifted or forgotten did not reach the notifications feature. Someone may be invited by a project they blocked, or not hear of one they let in again.
refusal-by-notifications-remember-languages = The notifications feature did not learn which language an account speaks. Its mails may go out in another language.
refusal-by-notifications-remember-project-names = A project's new name or its deletion did not reach the notifications feature. A notice may show the wrong project name, or stay listed after the project was deleted.
refusal-by-notifications-remember-who-signed-up = The notifications feature did not learn about a new sign-up. A notice cannot show this person's name.
refusal-by-outline-remember-deleted-projects = The outline feature did not learn that a project was deleted. So an outline could still be opened for that project.
refusal-by-outline-remember-projects-of-ideas = The outline feature did not learn which project a new idea belongs to. So an outline of a different project could attach it.
refusal-by-outline-remember-projects-of-scenes = The outline feature did not learn which project a new scene belongs to. So an outline of a different project could attach it.
refusal-by-outline-remember-roles = A change to a project's members did not reach the outline feature. The wrong people may be able to read or change the project's outline.
refusal-by-outline-remember-standing = The outline feature did not learn that a project was started, put in the trash, restored or deleted. Its outline may be shown while it is in the trash, or not shown after it was restored.
refusal-by-projects-remember-roles = A change to a project's members did not reach the projects feature. The wrong people may be able to see, change, trash or restore the project.
refusal-by-projects-remember-standing = The projects feature did not update who may do what in a project after it was started, put in the trash, restored or deleted. The project may be read or changed while it is in the trash, or not after it was restored.
refusal-by-readings-keep-work-languages = A project's details did not reach the readings feature. The work and copies made from now on may be marked with the work's old language.
refusal-by-readings-keep-work-titles = A project's name or its deletion did not reach the readings feature. The work may show the project's old name, or stay there after the project was deleted.
refusal-by-readings-keep-outlines = A work's outline did not reach the readings feature. The work may show its sections as they were before.
refusal-by-readings-keep-scene-texts = A scene's text did not reach the readings feature. The work may show it as it was before.
refusal-by-readings-let-guests-read = A guest who joined did not reach the readings feature. They cannot read the reading copy they joined.
refusal-by-readings-remember-account-names = An account's sign-up or deletion did not reach the readings feature. Its reading copies may name no maker, or still name a deleted account.
refusal-by-readings-remember-roles = A change to a project's members did not reach the readings feature. The wrong people may be shown the project's work.
refusal-by-readings-remember-standing = The readings feature did not learn that a project was started, put in the trash, restored or deleted. Its work may be shown while it is in the trash, or not shown after it was restored.
refusal-by-readings-forget-makers-of-deleted-accounts = The readings feature did not learn that an account was deleted. Its reading copies keep naming it as their maker.
refusal-by-readings-sweep-copies-of-deleted-project = The readings feature did not learn that a project was deleted. Its reading copies stay stored until each one's day of deletion, or for good.
refusal-by-remember-pictures = The members feature did not learn that an account changed or removed its picture. Members lists show the old picture, or the initial, for that account.
refusal-by-remember-project-members = A change to a project's members did not reach the accounts feature. An account may be deleted while it is still the last owner of a project that others are in. Or an account may be kept from being deleted although it is not such an owner.
refusal-by-remember-project-names = A project's new name or its deletion did not reach the invitations feature. An invitation into this project may show the wrong name.
refusal-by-remember-project-of-idea = The appearances feature did not learn which project a new idea belongs to. So the places where this idea appears are not shown.
refusal-by-remember-who-is-leaving = The members feature did not learn that an account asked to be deleted, or that it called the deletion off. The account's roles may still be changed although they should be frozen. Or they stay frozen although they should not.
refusal-by-remember-who-signed-up = The members feature did not learn the name of someone who signed up. The projects they join list them without a name.
refusal-by-restyle-quotation-marks-of-project = The quotation marks of a work were not all changed to its new style.
refusal-by-scenes-remember-projects-of-ideas = The scenes feature did not learn which project a new idea belongs to. So a scene of a different project could link this idea.
refusal-by-scenes-remember-roles = A change to a project's members did not reach the scenes feature. The wrong people may be able to read or write the project's scenes, or edit them together live.
refusal-by-scenes-remember-standing = The scenes feature did not learn that a project was started, put in the trash, restored or deleted. Its scenes may be shown while it is in the trash, or not shown after it was restored.
refusal-by-statistics-remember-roles = A change to a project's members did not reach the statistics feature. The wrong people may be shown the project's word counts.
refusal-by-statistics-remember-standing = The statistics feature did not learn that a project was started, put in the trash, restored or deleted. Its word counts may be shown while it is in the trash, or not shown after it was restored.
refusal-by-tell-outline-state = A change to an outline was not told to other features.
refusal-by-trash-remember-roles = A change to a project's members did not reach the trash feature. The wrong people may see the project's trash.
refusal-by-trash-remember-standing = The trash feature did not learn that a project was started, put in the trash, restored or deleted. Its trash may be shown while the project is in the trash, or not shown after it was restored.
refusal-by-unlink-deleted-idea = A deleted idea could not be unlinked from its scenes.
refusal-by-unpin-deleted-idea = A deleted idea could not be taken off a board.
refusal-by-withdraw-invitation-if-project-gone = An invitation was not withdrawn, although its project was deleted in the meantime. Its link may still be used to accept it.
refusal-by-withdraw-invitations-of-deleted-project = The open invitations into a deleted project were not withdrawn. Their links may still be used to accept them.
missing = There is nothing woven at this address.
not-found-hint = It may have been deleted, or the address is not quite right.
not-found-to-projects = To your projects

moment =
    { $day } { $month ->
        [1] Jan
        [2] Feb
        [3] Mar
        [4] Apr
        [5] May
        [6] Jun
        [7] Jul
        [8] Aug
        [9] Sep
        [10] Oct
        [11] Nov
       *[12] Dec
    } { $year }, { $hour }:{ $minute }

day =
    { $day } { $month ->
        [1] Jan
        [2] Feb
        [3] Mar
        [4] Apr
        [5] May
        [6] Jun
        [7] Jul
        [8] Aug
        [9] Sep
        [10] Oct
        [11] Nov
       *[12] Dec
    } { $year }

deletion-pending-heading = Your account is to be deleted
deletion-pending-asked = You asked for it on { $asked }. On { $until }, your account and the projects that only you are a member of will be deleted for good.
deletion-pending-nothing-lost = Until then, nothing is lost. If you keep your account, you stay signed in and find every project as you left it.
deletion-pending-keep = Keep my account
deletion-pending-let-go = Sign out, and let it be deleted
deletion-pending-by-the-operator = The operator of this Weaveling instance has scheduled your account for deletion on { $until }. Ask them if you want to keep it.
deletion-pending-sign-out = Sign out
your-account-heading = Your account
your-account-delete-heading = Delete this account
your-account-delete-hint = Your account and everything that belongs to it are deleted for good after 30 days.
your-account-delete = Delete this account…
your-account-delete-question = Delete your account?
your-account-delete-kept = You are signed out everywhere right away. Your account and your work are kept for 30 days, until { $until }. Sign in before then to keep everything. After that, it is gone for good.
your-account-delete-alone = Projects that only you are a member of are deleted too.
your-account-delete-comments = Delete my comments
your-account-delete-comments-hint = Otherwise they stay with the authors, without your name. Deleted ones show as “Comment deleted”, and replies from others stay.
your-account-delete-password = Your password, to be sure it’s you
your-account-keep = Keep my account
your-account-delete-confirm = Delete my account
your-account-hand-over-heading = Hand these projects over first
your-account-hand-over-hint = You are the only owner of projects that others are members of too. Make one of them an owner, or delete the project. Then you can delete your account.
your-account-hand-over-members = Members
your-account-hand-over-close = Close

sign-in-heading = Sign in
sign-in-email = Email address
sign-in-password = Password
sign-in-confirm = Sign in
passkey-sign-in = Sign in with a passkey
passkey-or-password = or with your password
passkey-not-touched = No passkey was used. Try once more, or sign in with your password.
passkey-failed = Your browser could not ask for a passkey. Sign in with your password.
sign-out = Sign out
refused-email-malformed = That is not an email address such as name@example.com.
refused-email-too-long = An email address can be at most { $max } characters long; this one has { $actual }.
refused-account-name-blank = An account needs a name.
refused-account-name-control-character = A name cannot hold control characters.
refused-account-name-too-long = A name can be at most { $max } characters long; this one has { $actual }.
refused-password-too-short = A password needs at least { $min } characters; this one has { $actual }.
refused-password-too-long = A password can be at most { $max } characters long; this one has { $actual }.
refused-verification-code-wrong = That code is wrong or no longer valid. Ask for a new one if needed.
refused-sign-in-refused = The email address or the password is wrong.
refused-address-not-verified = This email address is not confirmed yet. Enter the code we sent to it.
refused-not-signed-in = Please sign in first.
sign-up-heading = Sign up
sign-up-name = Your name
sign-up-password-hint = At least 12 characters.
sign-up-confirm = Sign up
sign-up-instead = No account yet? Sign up
sign-in-instead = Already have an account? Sign in
set-up-heading = Set up this Weaveling instance
set-up-hint = This Weaveling instance has no operator yet. Sign up with the code from the server's log. Once your address is confirmed, you are its operator.
set-up-code = Code from the server's log
invitation-accept-heading = You have been invited
invitation-accept-hint = Choose your name and a password. Your account uses the email address the invitation came to.
invitation-signed-in = You are signed in as { $email }. Accept the invitation to join the project it is for.
invitation-accept = Accept
invitation-accepted = Invitation accepted. The project will appear in your list in a moment.
invitation-decline = Decline
invitation-declined = You turned down the invitation.
invitation-decline-instead = Decline the invitation instead
invitation-declined-heading = Invitation declined
invitation-declined-hint = You declined it. The person who invited you will see that, and the link no longer works.
notifications = Notifications
notifications-waiting = Notifications: { $count } new
notifications-none = Nothing new just now.
notifications-more = { $count } more are waiting. Dismiss some to see them.
ago-just-now = just now
ago-minutes = { $minutes } min ago
ago-hours = { $hours } h ago
notice-invitation-by = { $by } invites you into { $project } as { $role ->
        [owner] an owner
        [author] an author
       *[reader] a reader
    }.
notice-invitation = You are invited into { $project } as { $role ->
        [owner] an owner
        [author] an author
       *[reader] a reader
    }.
notice-invitation-until = Open until { $day }
notice-mentioned-open = Show the comment
notice-shared-read = Read the copy
notice-comments-given-by = { $by } left { $given } on a reading copy of { $project }.
notice-comments-given = Someone left { $given } on a reading copy of { $project }.
notice-comments-given-comments = { $count ->
        [one] 1 comment
       *[other] { $count } comments
    }
notice-comments-open = Show the feedback
notice-replied-by = { $by } replied to a comment in { $project }.
notice-replied = Someone replied to a comment in { $project }.
notice-replied-open = Show the thread
notice-not-delivered-open-copy = Open the reading copy
notice-not-delivered-open-invitations = Open the invitations
notification-settings-heading = Notification settings
notification-settings-lead = Choose how you hear of each kind of notice.
notification-settings-kinds = What you are told of
notification-settings-mail-to = Mail goes to { $email }, the address you sign in with.
notification-settings-mentioned = Someone mentions you
notification-settings-mentioned-hint = In a comment or a reply
notification-settings-comments = Feedback on something you watch
notification-settings-comments-hint = Comments for the members and for the readers. You watch the things you create automatically.
notification-settings-replied = Replies to something you watch
notification-settings-replied-hint = On your comments, and where you replied
notification-settings-shared = Something is shared with you
notification-settings-shared-hint = A reading copy, by a link made for your address
notification-settings-invited = You are invited to a project
notification-settings-invited-hint = It always waits in your bell to be answered
notification-settings-role = Your role changes
notification-settings-role-hint = In a project you belong to
notification-settings-saved = Saved.
blocked-heading = Blocked
blocked-lead = What may not reach you, and how to allow it again.
blocked-projects = Projects that may not invite you
blocked-projects-none = None yet. You can block a project when you decline its invitation.
blocked-projects-hint = May neither invite you nor share anything with you
blocked-projects-allow = Allow again
blocked-projects-allowed = The project may invite you again.
blocked-mail = Mail from this instance
blocked-mail-stopped = No mail from { $instance }
blocked-mail-hint = Nobody here can have you mailed. Mails you ask for still come.
blocked-mail-allow = Mail me again
blocked-mail-allowed = You get mail from this Weaveling instance again.
blocked-address-title = Let a project invite you again
blocked-address-hint = Did you ask a project not to invite you again, from a mail it sent you? Give the address it wrote to, and we mail it a link to what it blocks.
blocked-address-email = Your address
blocked-address-ask = Mail me a link
blocked-address-account = Have an account at this address? Its blocks are under Your account › Blocked.
blocked-address-sign-in = Sign in
blocked-address-mailed-title = Check your mail
blocked-address-mailed = We mailed a link to { $address }. It opens what this address blocks here, and works for one day.
blocked-address-mailed-nothing = Nothing there after a few minutes? Look among your spam, then ask again.
blocked-address-mail-again = Mail it again
blocked-address-another = Another address
blocked-address-listed-title = What your address blocks
blocked-address-listed-lead = What may not reach the address this link was mailed to, and how to allow it again.
blocked-address-projects-none = None. A project is blocked from the link in a mail it sent you, when you ask to be forgotten.
blocked-address-nowhere-title = This link no longer works
blocked-address-nowhere = A link to what your address blocks works for one day, and only whole. Ask for a new one, or copy it from the mail once more.
blocked-address-ask-anew = Ask for a new link
notification-way-bell = Bell
notification-way-mail = Mail
notification-way-both = Bell and mail
notification-way-nothing = Nothing
notice-invitation-unnamed-project = a project
notice-invitation-join = Join
notice-invitation-decline = Decline
notice-invitation-decline-asked = Decline the invitation?
notice-block-project = Don't invite me to this project again
notice-back = Back
notice-block-offer = Don’t invite me again…
notice-block-asked = Keep this project from inviting you again? The notice is dismissed with it.
notice-block-confirm = Don’t invite me again
notice-invitation-joined = You joined { $project }. It will appear in your list in a moment.
notice-invitation-declined = You turned down the invitation to { $project }.
notice-not-delivered-shared-copy = a reading copy
notice-not-delivered-shared = The invitation for { $to } to { $copy } of { $project } could not be delivered. Pass its link on by hand.
notice-not-delivered-invitations = the invitations
notice-not-delivered-invited-project = The invitation for { $to } to { $project } could not be delivered. Withdraw it under { $invitations } and invite again later.
notice-not-delivered-invited-instance = The invitation for { $to } to this Weaveling instance could not be delivered. Withdraw it under { $invitations } and invite again later.
notice-shared-copy = a reading copy
notice-shared-by = { $by } shares { $copy } of { $project } with you.
notice-shared = Someone shares { $copy } of { $project } with you.
notice-mentioned-comment = in a comment
notice-mentioned-by = { $by } mentioned you { $comment } in { $project }.
notice-mentioned = You were mentioned { $comment } in { $project }.
notice-unnamed-project = a project
notice-role-changed-by = { $by } made you { $role ->
        [owner] an owner
        [author] an author
       *[reader] a reader
    } of { $project }.
notice-role-changed = You are now { $role ->
        [owner] an owner
        [author] an author
       *[reader] a reader
    } of { $project }.
code-heading = Confirm your address
code-sent = We sent a code to { $email }.
code-field = Code
code-confirm = Confirm
code-again = Send a new code
code-sent-again = A new code is on its way.
code-confirmed = Your address is confirmed. You can sign in now.
code-enter = Enter the code
unreachable-heading = The server is out of reach
try-again = Try again
account-menu = Account: { $name }
reset-instead = Forgot your password?
reset-heading = Set a new password
reset-ask = Send a code
reset-password = New password
reset-confirm = Set the new password
reset-done = Your new password is set. You can sign in with it now.
back-to-sign-in = Back to signing in
refused-too-many-tries =
    { $minutes ->
        [one] Too many tries. Please wait a minute before trying again.
       *[other] Too many tries. Please wait { $minutes } minutes before trying again.
    }
refused-limit-reached = There is no room for more here. At most { $most } fit.
refused-too-often =
    { $minutes ->
        [one] You did this very often just now. Please wait a minute.
       *[other] You did this very often just now. Please wait { $minutes } minutes.
    }
refused-operator-code-wrong = This is not the code the server logged.
account-menu-operator = Manage instance
path-account = Your account
path-person = Person
person-not-there-heading = Nobody to see here
person-not-there = This person is not there, or you share no project with them.
person-more-later = More about the people you write with will come here.
security-heading = Security
security-hint = How you sign in to this Weaveling instance.
security-second-step = Second step
security-second-step-hint = After your password, Weaveling can ask for a second step, so that a password alone is not enough to sign in.
security-second-step-on = On since { $when }
security-second-step-off = Off
security-ways = Ways to sign in
security-ways-none = Only your password so far.
security-mark-alone = signs in alone
security-mark-second-step = second step
security-app = Authenticator app
security-app-on-since = On since { $when }
security-app-actions = Actions for the authenticator app
security-codes = Recovery codes
security-codes-left = { $left } of 10 left
security-set-up-app = Set up an authenticator app
security-password = Your password, to be sure it’s you
security-key-named = Security key “{ $name }”
security-key-added = Added { $when }
security-key-actions = Actions for { $name }
security-add-key = Add a security key
key-name = Name
key-name-example = YubiKey blue
key-made-heading = Your key is made
key-made-hint = Your browser has registered it. Give it a name you will recognise. You will use it as the second step after your password.
key-made-dismiss = Don’t add it
key-made-done = Add the key
key-added = The key is added. You were signed out everywhere else.
key-added-with-codes = The key is added, and signing in now asks for a second step. You were signed out everywhere else.
key-not-made = No key was made.
key-held-here = This key is added to your account already.
key-failed = Your browser could not make a key. Try another browser or key.
key-rename = Rename
key-rename-heading = Rename “{ $name }”
key-rename-confirm = Save
key-remove = Remove
key-remove-heading = Remove “{ $name }”?
key-remove-hint = You can no longer sign in with this key, and you are signed out everywhere else.
key-remove-confirm = Remove
key-removed = The key is removed. You were signed out everywhere else.
security-passkey-named = Passkey “{ $name }”
security-add-passkey = Add a passkey
security-new-passkey = Passkey
security-new-key = Security key
security-welcome = Your account is ready. A passkey or a second step can be added now, or any time later on this page.
security-welcome-later = Not now, take me to my projects
key-promote = Use as passkey
key-promote-heading = Make “{ $name }” a passkey
key-promote-hint = The key is set up again as a passkey, so it can sign you in on its own. Your browser asks you to touch it, and for its PIN or your fingerprint. It then replaces the key as it is now. If it was your only second step, signing in no longer asks for one, your recovery codes stop working, and you are signed out everywhere else.
key-promote-confirm = Make it a passkey
key-promoted = The key is now a passkey and signs you in on its own.
key-demote = Use as second step
key-demote-heading = Use “{ $name }” as a second step
key-demote-hint = The passkey no longer signs you in on its own. Signing in asks for your password first, then for the key. You are signed out everywhere else.
key-demote-confirm = Use as second step
key-demoted = The passkey is now your second step.
key-demoted-with-codes = The passkey is now your second step, and signing in asks for it after your password. You were signed out everywhere else.
two-step-unavailable = This Weaveling instance does not support two-step sign-in yet. Ask its operator to set it up.
two-step-set-up-anew = Set up again
two-step-set-up-heading = Set up two-step sign-in
two-step-set-up-hint = After your password, Weaveling will ask for a code from an app on your phone.
two-step-scan = 1 · Scan this with your authenticator app
two-step-qr = QR code for your authenticator app
two-step-cannot-scan = Can’t scan? Type this key:
two-step-copy-key = Copy key
two-step-code = 2 · Enter the code your app shows
two-step-cancel = Cancel
two-step-confirm = Confirm
two-step-nothing-yet = Nothing changes until this code is confirmed.
two-step-on-now = Two-step sign-in is on. You were signed out everywhere else.
two-step-codes-heading = Keep these recovery codes
two-step-codes-hint = If you lose your phone, you can use each code once instead of the app’s code. They are shown only now.
two-step-codes-download = Download as text
two-step-codes-copy = Copy
two-step-codes-print = Print
two-step-codes-kept = I have kept them somewhere safe
two-step-done = Done
copy-done = Copied
copy-refused = Could not copy
second-step-code = The code your app shows for Weaveling
second-step-confirm = Confirm
second-step-key-touch = Touch your security key.
second-step-key-use = Use the key
second-step-key-not-touched = No key was touched. Try once more, or use another way.
second-step-key-failed = Your browser could not ask for the key. Use another way.
second-step-another-way = Use another way
second-step-first-from-now-on = Use this way first from now on
another-way-heading = Another way
another-way-hint = Choose how to confirm it is you this time.
another-way-key = Security key
another-way-key-hint = Touch your key
another-way-app = Authenticator app
another-way-app-hint = Type the code it shows
another-way-recovery = Recovery code
another-way-recovery-hint = Each code works once
another-way-asked-first = Asked first right now
security-preferred-way = Ask first for
security-preferred-key = A security key
security-preferred-key-hint = Touch the key
security-preferred-app = The authenticator app
security-preferred-app-hint = Type the code it shows
security-preferred-last-used = The one I used last
security-preferred-last-used-hint = Whichever way you used last time, on any device
second-step-recovery-code = One of your recovery codes
second-step-recovery-hint = Each code works once. Upper or lower case, with or without the dash.
second-step-no-codes = No codes left and no phone? The operator of this Weaveling instance can turn two-step sign-in off for you.
second-step-not-you = not you?
second-step-ran-out = Signing in took too long. Please sign in again.
recovery-note = You signed in with a recovery code; { $left } are left. Lost your phone?
recovery-note-last = That was your last recovery code. Create new ones, or set up two-step sign-in again, before you sign out.
recovery-note-set-up-anew = Set up two-step sign-in again
two-step-draw-codes = Create new codes
two-step-draw-codes-hint = The new codes replace the old ones, which then no longer work.
two-step-codes-drawn = New recovery codes were created. The old ones no longer work.
two-step-turn-off = Turn off
two-step-turn-off-hint = Signing in no longer asks for a code from your app, and you are signed out everywhere else. If no key is set up as a second step, your recovery codes stop working too.
two-step-set-up-password-hint = Enter your password first. Then you will see the code to add to your app. Setting it up again replaces the app you use now and your recovery codes.
security-add-passkey-hint = Enter your password first. Then your browser asks for the passkey.
security-add-key-hint = Enter your password first. Then your browser asks for the key.
security-password-go-on = Go on
two-step-turned-off = Two-step sign-in is off. You were signed out everywhere else.
instance-account-two-step = Two-step sign-in
instance-account-ways-in = Ways of signing in
instance-account-actions = Actions for { $name }
instance-ways-dialog = How { $name } signs in
instance-ways-password = Password
instance-ways-password-hint = Set when signing up, changed by a password reset
instance-ways-always-kept = cannot be removed
instance-ways-signs-in-alone = signs in on its own
instance-ways-second-step = second step
instance-ways-remove = Remove
instance-ways-remove-named = Remove { $name }
instance-ways-turn-off = Turn off
instance-ways-turn-off-app = Turn off the app
instance-ways-removing = Removing “{ $name }”
instance-ways-turning-off = Turning off the authenticator app
instance-ways-still-password = { $name } still signs in with the password. They are signed out everywhere.
instance-ways-still-second-step = { $name } still signs in with the password and a second step. They are signed out everywhere.
instance-ways-password-alone = { $name } will sign in with the password only, until they set up a second step again. Their recovery codes stop working, and they are signed out everywhere.
instance-ways-make-sure = Make sure first, outside Weaveling, that it really is them asking. Their account’s history shows that you did this.
instance-ways-keep = Keep it
instance-ways-remove-passkey = Remove the passkey
instance-ways-remove-key = Remove the key
instance-ways-close = Close
operator-heading = Manage instance
operator-you-are = You are the operator of this Weaveling instance.
operator-become-heading = Become the operator
operator-become-hint = Enter the code the server wrote to its log when it started.
operator-code = Code
operator-become-confirm = Become the operator
operator-no-accounts = This Weaveling instance has no accounts, so it has no operator.
refused-account-locked = This account is locked.
refused-not-an-operator = Only the operator of this Weaveling instance may do this.
refused-operator-cannot-be-locked = An operator cannot be locked.
refused-lock-reason-blank = Locking an account needs a reason.
refused-lock-reason-control-character = A reason cannot hold control characters.
refused-lock-reason-too-long = A reason can be at most { $max } characters long; this one has { $actual }.
refused-account-id-invalid = That is not a valid account ID.
refused-account-not-found = There is no such account.
instance-sections = Sections
instance-accounts-heading = Accounts
instance-accounts-more = Show more
instance-account-signed-up = Signed up on { $when }
instance-account-unverified = Address not confirmed
instance-invitations-heading = Invitations
instance-invite-confirm = Invite
instance-invite-emails = Email addresses
instance-invite-emails-hint = Separate them with commas or spaces, or paste a list. Each gets an invitation of its own.
instance-invitation-withdraw = Withdraw
instance-invitation-invite-again = Invite again
instance-invitations-none = Nobody is invited just now.
instance-invitations-more = Show more invitations
instance-invitation-issued = Invited on { $when }
instance-invitation-open = Open until { $when }
instance-invitation-expired = Expired on { $when }
instance-invitation-declined-address-has-account = Not needed: this email address already has an account
instance-invitation-declined-turned-down = Declined
instance-account-operator = Operator
instance-account-locked = Locked since { $when }
instance-account-lock = Lock…
instance-account-unlock = Unlock
instance-account-leaving = To be deleted on { $when }
instance-account-delete = Delete account…
instance-account-keep = Keep this account
instance-delete-dialog = Delete { $name }’s account?
instance-delete-hint = { $name } is signed out everywhere and cannot sign in. Their account is kept for 30 days, until { $until }, and you can keep it until then. After that, it is deleted together with the projects that only they are a member of. Make sure first, outside Weaveling, that this is wanted. Their account’s history shows that you did this.
instance-delete-hand-over = { $name } is the last owner of projects that others are members of. They have to hand them over first.
instance-delete-confirm = Delete the account
instance-lock-dialog = Lock { $name }
instance-lock-hint = { $name } is signed out at once and cannot sign in again until the account is unlocked. The reason is stored with the lock and shown here.
instance-lock-reason = Reason
instance-lock-confirm = Lock
refused-last-operator = The last operator cannot give up the role, or nobody could manage this Weaveling instance.
refused-operator-address-not-verified = Only an account whose address is confirmed can become an operator.
refused-locked-cannot-become-operator = A locked account cannot become an operator.
refused-signing-up-by-invitation-only = Signing up to this Weaveling instance is by invitation only.
refused-invitation-invalid = This invitation link is invalid or no longer works.
refused-invitation-expired = This invitation has expired. Ask for a new one.
refused-invitation-paused = The project of this invitation is in the trash. The invitation can be accepted once the project is restored.
refused-email-address-has-account = This email address already has an account. Sign in instead.
refused-invitation-for-another-address = This invitation was sent to another address. Sign in with that address to accept it.
refused-invitation-not-by-an-operator = Signing up to this Weaveling instance takes an invitation from its operator. Ask the operator to invite you.
refused-totp-unavailable = This Weaveling instance does not support two-step sign-in yet. Ask its operator to set it up.
refused-totp-nothing-being-set-up = Setting up two-step sign-in has to begin again.
refused-totp-code-wrong = That is not the code your app shows. Wait for the next one and try again.
refused-recovery-code-wrong = That is not one of your recovery codes, or it was used already.
refused-no-second-factor = This account has no two-step sign-in.
refused-keys-unavailable = This Weaveling instance cannot add keys yet. Ask its operator to set its public URL.
refused-no-key-being-added = Adding the key has to begin again.
refused-no-key-being-asked = Asking for the key has to begin again.
refused-key-refused = Your browser’s answer did not create a key for this Weaveling instance. Try once more.
refused-key-held-already = This key is added to an account already.
refused-no-such-key = This account has no such key.
refused-key-id-invalid = That is not a valid key ID.
refused-key-name-taken = Another of your keys has this name already.
refused-key-name-blank = A key needs a name.
refused-key-name-control-character = A key’s name cannot hold control characters.
refused-key-name-too-long = A key’s name can be at most { $max } characters long; this one has { $actual }.
refused-too-many-keys = An account holds at most 20 keys. Remove one first.
refused-password-wrong = That is not your password.
refused-projects-to-hand-over = You are the last owner of projects that others are members of. Make someone else an owner of each first.
refused-no-deletion-pending = No deletion of this account is pending.
refused-deletion-asked-by-the-operator = The operator of this Weaveling instance asked for this account to be deleted, so only the operator can cancel it.
refused-preferred-way-unknown = Choose the app, a key, or the way you used last.
refused-key-role-unknown = A key is either a passkey or a second step.
instance-account-appoint = Make operator
instance-account-dismiss = Take away the operator role
instance-appoint-dialog = Make { $name } an operator
instance-appoint-hint = { $name } can then manage this Weaveling instance as you do: list the accounts, lock and unlock them, and appoint and dismiss operators.
instance-appoint-confirm = Make operator
instance-dismiss-dialog = Take the operator role from { $name }
instance-dismiss-hint = { $name } can then no longer manage this Weaveling instance.
instance-dismiss-yourself-hint = You can then no longer manage this Weaveling instance, and only another operator can give the role back.
instance-dismiss-confirm = Take away the role
refused-public-url-missing = This Weaveling instance does not know where it is served, so its invitations would lead nowhere. Ask its operator to set its public URL.
refused-invitation-id-invalid = That is not a valid invitation ID.
refused-invitation-not-found = There is no such invitation.
refused-invitation-already-accepted = This invitation has already been accepted.
refused-too-late-to-try-again = This change is too old to be tried again.
refused-listener-invalid = That is not a valid listener name.
refused-rebuild-unknown-list = There is no such list to rebuild.
refused-rebuild-already-running = This list is being rebuilt already.

members-link = Members
members-link-of = Members: { $names }
share = Share
share-title = Share “{ $project }”
share-people = People with access
share-invited = Invited
share-all-members = All members and invitations
members-heading = Members
members-hint = Who may read and write this project.
members-you = (you)
members-unnamed = Not known by name yet
presence-here = Writing here
presence-writing = { $name } is writing here
formatting = Formatting
formatting-bold = Bold
formatting-italic = Italic
formatting-quote = Quotation marks
formatting-clear = Remove formatting
formatting-link = Link
formatting-comment = Comment (Ctrl+Alt+M)
formatting-link-address = Address of the link
formatting-link-set = Set link
formatting-link-remove = Remove link
formatting-link-refused = Only web addresses and email addresses can be links.
figure-toolbar = Image
figure-small = Small
figure-medium = Medium
figure-full = Full width
figure-remove = Remove image
figure-missing = Image not available
figure-caption = Caption
image-uploading = Uploading { $name }…
image-choice-title = Insert an image
image-choice-whose = Whose images
image-choice-project = This project
image-choice-mine = My images
image-choice-upload = Upload new…
image-choice-none = No images yet.
image-choice-more = Show more
image-choice-cancel = Cancel
image-choice-delete = Delete this image
image-choice-delete-asking = Delete this image for good?
image-choice-delete-confirm = Delete
image-choice-delete-keep = Keep
image-choice-in-use = This image is still used in:
image-choice-in-use-hint = Remove it there first, then delete it.
image-choice-in-copy-hint = A reading copy keeps its images until it is deleted.
image-choice-here = Image uploaded on { $when }
image-choice-own = Your own image, uploaded on { $when }
image-choice-elsewhere = Image in { $project }, uploaded on { $when }
image-choice-elsewhere-unnamed = Image in another project, uploaded on { $when }
image-copying = Adding the image…
adding-insert = Insert
adding-image = Image…
members-role-owner = Owner
members-role-author = Author
members-role-reader = Reader
roles-changed = Your role has been changed to { $role }.
members-invite-someone = Invite someone
members-role-owner-may = Invites people, changes roles and deletes the project.
members-role-author-may = Reads and writes.
members-role-reader-may = Only reads.
members-role-of = Role of { $name }
members-remove = Remove
members-leave = Leave
members-sections = Sections
members-people = People
members-invited = Invited
members-invite-as = As
members-invite-people = Email addresses or people you work with
members-invite-people-hint = Separate addresses with commas or spaces. People you work with are told by a notice; their addresses are never shown.
members-worked-with = People you work with
members-worked-with-in = With you in { $projects }
members-only-owner = Owner, the only one
members-last-owner-heading = You are its only owner
members-last-owner-hint = Before you leave, make someone else an owner. Otherwise nobody could invite, change roles or move this project to the trash.
members-new-owner = New owner
members-candidate = { $name } ({ $role })
members-stay = Stay
members-hand-over = Hand over and leave
members-alone-heading = Nobody else is in it
members-alone-hint = This project has no other members, so if you left, nobody would be left in it. Move it to the trash instead, where it can be restored for 30 days, or invite someone and hand it over first.
members-trash-project = Move the project to the trash

decimal-point = { "." }
size-bytes = { $amount }{ "\u00A0" }B
size-kilobytes = { $amount }{ "\u00A0" }KB
size-megabytes = { $amount }{ "\u00A0" }MB
size-gigabytes = { $amount }{ "\u00A0" }GB
size-terabytes = { $amount }{ "\u00A0" }TB

refused-asset-id-invalid = That is not a valid image ID.
refused-asset-not-an-image = This file is not an image Weaveling can use. Upload a JPEG, PNG, GIF or WebP image.
refused-asset-image-unreadable = This image could not be read. It may be damaged.
refused-asset-image-too-large = This image is too large. It can have at most 50 megapixels, and no side longer than 16,384 pixels.
refused-asset-limit-reached =
    { $bound ->
        [upload] An image can be at most { $most } large.
        [instance] This Weaveling instance has no room left for this image. It holds { $used } of { $most }. Ask whoever manages it for more room.
        [account] You have no room left for this image. You use { $used } of { $most }. Delete what you no longer need under Storage in your account.
        [project] This project has no room left for this image. It uses { $used } of { $most }. Delete images it no longer uses, or ask whoever manages this Weaveling instance for more room.
       *[other] There is no room left for this image.
    }
refused-asset-no-account = Only a signed-in account can keep images of its own.
refused-asset-limit-uncountable = That limit is too large.
refused-asset-sort-unknown = The list cannot be sorted that way.
refused-asset-type-unknown = Assets of that type cannot be listed.
refused-image-from-elsewhere = An image from elsewhere was left out. Only images you copied out of your own projects are taken along.
refused-asset-cursor-invalid = The list cannot go on from there. Load it again.

storage-heading = Storage
storage-used = { $used } of { $most } used
storage-used-unbounded = { $used } used
storage-lead = All media you uploaded, into projects and as your own.
storage-hint = Delete what you no longer need to free up storage.
storage-sort = Sort by
storage-sort-newest = Newest first
storage-sort-largest = Largest first
storage-media = Your media
storage-none = You have not uploaded anything yet.
storage-own = Your own file
storage-in-project = In { $project }
storage-in-a-project = In a project
storage-detail = { $size } · uploaded on { $when }
storage-more = Show more
storage-view = Show bigger
storage-view-close = Close
storage-used-in = Used in
storage-use-picture = Your account picture
storage-use-other = Something this version does not know
storage-use-finding = Looking for the scene…
storage-use-scene-closed = A scene you cannot open
storage-use-reading-copy = Reading copy “{ $name }”
storage-use-reading-copy-until = Reading copy “{ $name }”, deleted on { $day }
storage-use-finding-copy = Looking for the reading copy…
storage-use-reading-copy-closed = A reading copy you cannot open
storage-delete = Delete
storage-mark-picture = your account picture
storage-mark-in-use = in use
storage-mark-read-only = read only
storage-delete-heading = Delete this file?
storage-delete-hint = The file is deleted for good. This cannot be undone.
storage-delete-confirm = Delete the file

size-unit-megabytes = MB
size-unit-gigabytes = GB
instance-storage-hint = How much storage the media on this Weaveling instance use.
instance-storage-accounts = Accounts
instance-storage-find = Find an account
instance-storage-find-hint = Name or email address
instance-storage-none = No account uses any storage yet.
instance-storage-no-match = No account matches.
instance-storage-own-limit = Own limit
instance-storage-change-limit = Change limit
instance-storage-limit-heading = Storage limit for { $name }
instance-storage-limit-hint = Without an own limit, the account gets the default limit for accounts.
instance-storage-limit-amount = Limit
instance-storage-limit-unit = Unit
instance-storage-limit-invalid = Enter a number greater than 0.
instance-storage-limit-cancel = Cancel
instance-storage-limit-default = Use the default limit
instance-storage-limit-save = Save

instance-storage-projects = Projects
instance-storage-find-project = Find a project
instance-storage-find-project-hint = Project name
instance-storage-no-projects = No project uses any storage yet.
instance-storage-no-project-match = No project matches.
instance-storage-owners = Owners: { $names }
refused-picture-id-invalid = That is not a valid picture ID.
refused-language-unknown = Weaveling does not speak that language.
refused-asset-in-use = This file is still in use, so it cannot be deleted.
your-account-picture-hint = Shown in the masthead and wherever members are listed.
your-account-picture-choose = Choose a picture…
your-account-picture-change = Change the picture…
your-account-picture-remove = Remove the picture
your-account-picture-unreadable = This file could not be read as an image.
picture-replaced-heading = What should happen to your previous picture?
picture-replaced-hint = You can keep it as a file in your storage, or delete it for good.
picture-keep = Keep it as a file
picture-delete = Delete it
picture-frame-heading = Choose what your picture shows
picture-frame-hint = Drag the picture to move it, and zoom in with the slider. The circle shows what others see.
picture-frame-move = The picture. Drag it or use the arrow keys to move it.
picture-frame-zoom = Zoom
picture-frame-confirm = Use this picture
picture-removed-heading = Remove your picture?
picture-removed-hint = You can keep the picture as a file in your storage, or delete it for good.
picture-remove-keep = Remove, keep the file
picture-remove-delete = Remove and delete the file
your-account-security-on = Two-step sign-in is on
your-account-security-off = No second step is set up yet
your-account-codes-left = { $left } of 10 recovery codes left
your-account-security-manage = Manage security
your-account-storage-link = Your media
your-account-notifications-hint = Choose how you hear of mentions, of what is shared with you, and of changed roles.
your-account-notifications-link = Choose how you are told
links-open = Share…
copy-bar = This copy
watching = Watching
watching-told = Be told of new feedback on this copy
copy-watched = You watch this copy.
links-title = Links to “{ $copy }”
links-intro = Whoever follows a link reads this copy and comments on it, and nothing else of the project. Their comments stay when a link is withdrawn.
links-new = New link
links-none = No links yet. Make one to share this copy with people outside the project.
links-joined = { $joined } joined
links-joined-of = { $joined } of { $at_most } joined
links-password = asks a password
links-made = made { $day }
links-withdrawn-on = withdrawn { $day }
links-copy = Copy link
links-withdraw = Withdraw
links-withdraw-asked = Nobody joins through it any more, and whoever did can’t come back. Their comments stay.
links-withdraw-confirm = Withdraw for good
links-keep = Keep it
links-show-all = { $withdrawn ->
        [0] Show all { $count } links
       *[other] Show all { $count } links, { $withdrawn } of them withdrawn
    }
links-close = Close
links-new-title = A new link
links-purpose = What it is for
links-purpose-hint = Only you and the other authors see this, to tell links apart.
links-how-many = How many may join
links-anyone = Anyone with it
links-at-most = At most
links-at-most-count = At most this many
links-counted = Counted as people join, not as they come back.
links-ask-password = Ask for a password
links-password-field = The password
links-password-once = Pass it on now: it isn’t shown again.
links-until = The link works until the copy closes, or until you withdraw it.
links-make = Make the link
links-tab = Links · { $count }
joined-tab = Who joined · { $count }
known-tab = Known guests · { $count }
links-tab-short = Links
joined-tab-short = Joined
known-tab-short = Known
known-none = Nobody can be invited again yet. Guests show up here once they allow it when they join.
known-copy = read { $copy }
known-contacted = last contacted { $day }
known-with-account = has an account
known-invite = Invite to { $copy }
known-invited = Invited
known-in-copy = In { $copy }
known-remove = Remove
known-remove-asked = Remove { $name }?
known-remove-only-hint = They keep reading where they joined, but you can no longer invite them again, and they are no longer mailed when mentioned.
known-remove-entirely-hint = As if they asked to be forgotten: their access ends, their drafts are deleted, and their name and address are forgotten. What they sent stays.
known-keep = Keep them
known-remove-only = Only from this list
known-remove-entirely = Entirely
links-invite = Invite by email
invite-title = Invite by email
invite-addresses = Email addresses or known guests
invite-addresses-hint = Separate them with commas or new lines, or paste a list. Each one gets a link of their own, which only they can join through.
invite-remove = Remove { $address }
invite-not-an-address = “{ $address }” is not an email address.
invite-too-many = At most { $max } at once.
invite-language = Language of the invitation
invite-language-hint = The mail is written in it. It starts as the language you use Weaveling in.
invite-suggested = Known guests
invite-known-told = Known guests are told in the language they joined with.
invite-password-tell = Tell them the password yourself, by mail, by message or in person. The invitation only says that the link asks for one; it never holds the password.
invite-until = The links work until the copy closes, or until you withdraw them.
invite-send = { $count ->
        [one] Send the invitation
       *[other] Send { $count } invitations
    }
links-for-one = for one person
links-known = known guest
links-told-by-notice = told by a notice
links-mail-again = Mail again
links-mail-again-asked = Mail the invitation to { $address } again? It holds the same link as before.
links-mail-again-confirm = Mail it again
links-more = More for { $link }
invited = { $count ->
        [one] The invitation is on its way.
       *[other] { $count } invitations are on their way.
    }
joined-none = Nobody joined yet.
joined-through = through “{ $purpose }”
joined-on = joined { $day }
joined-with-account = has an account
joined-by-email = reachable by email
joined-no-email = no email
joined-shut-out-on = shut out { $day }
joined-former-account = A former account
joined-shut-out = Shut out
joined-let-back-in = Let back in
joined-shut-out-asked = Shut { $name } out? They can no longer read this copy or comment on it. Feedback they already gave stays. Drafts they have not sent are dropped after 7 days, unless you let them back in.
joined-keep = Keep them
joined-shut-out-confirm = Shut out
joined-send-again = Send their link again
joined-send-again-asked = Send { $name } a new link? It goes by mail to the address they left. The link they have now stops working, and they are signed out on every device until they open the new one. Feedback they already gave stays.
joined-send-again-confirm = Send it again
joined-sent-again = new link sent
joined-not-sent-again = not mailed
guest-shared-by = { $by } shares with you
guest-shared = Shared with you
guest-open-until = open for your feedback until { $day }
guest-open = open for your feedback
guest-password = Password
guest-password-hint = Access requires a password.
guest-name = Your name
guest-name-hint = The authors see it with your comments.
guest-email = Your email, if you like
guest-email-hint = We send you your own link to come back from any device. It also lets the authors mention you. Nobody sees the address.
guest-email-invited-hint = Filled in from your invitation. We send you your own link to come back from any device. Change it, or clear it if you would rather not.
guest-mentions-by-mail = Tell me by mail when someone mentions me
guest-mentions-by-mail-hint = Someone working on it may mention you in a comment. Each mail says how to stop them.
guest-start = Start reading
guest-as-yourself = Read as { $name }
guest-as-yourself-hint = Your comments carry your name. You join this copy only, not the project.
guest-as-guest-instead = Join as a guest instead
guest-for-account = This invitation was made for your account. Sign in, and you find it in your notifications.
guest-for-account-sign-in = Sign in
guest-how-to-read = How do you want to read?
guest-way-guest = As a guest
guest-way-guest-hint = Only a name. No account needed.
guest-way-new-account = With a new account
guest-way-new-account-hint = You find all that is shared with you in one place.
guest-way-sign-up = Sign up…
guest-sign-up-to-read = Sign up to read “{ $subject }”. Then you read it as yourself.
guest-way-account = With your account
guest-way-account-hint = Sign in here. Then you read as yourself.
guest-way-sign-in = Sign in…
guest-sign-in-to-read = Sign in to read “{ $subject }”. Then you read it as yourself.
guest-another-way = Choose another way
guest-own-link-title = Your own link
guest-own-link = It brings you back as yourself, on any device. Keep it to yourself: whoever has it reads and writes as you.
guest-own-link-label = Your own link
guest-copy-own-link = Copy
guest-own-link-mailed = We sent it to your email as well.
shared-with-you = Shared with you
shared-listings = Your lists
shared-with-you-tagline = Works others asked you to read. You give feedback on them; they stay theirs.
shared-with-you-empty = Nothing is shared with you yet.
shared-reading-copy = Reading copy
shared-reading-copy-by = Reading copy · shared by { $by }
shared-closed-on = closed for feedback on { $day }
shared-drafts-waiting = { $drafts ->
        [one] 1 draft not sent
       *[other] { $drafts } drafts not sent
    }
shared-joined = joined { $day }
guest-nowhere-title = This link doesn’t lead to anything
guest-nowhere = It may have been withdrawn or deleted. Ask whoever sent it to you.
guest-sign-in-nowhere = A link from a mail signs you in once, within seven days. Your own link still brings you back.
guest-full-title = This link lets nobody else in
guest-full = Everyone it was made for has joined. Ask whoever sent it to you for one of your own.
guest-closed-title = This is closed
guest-closed = It can’t be read or commented on any more.
guest-welcome-back = Welcome back, { $name }
guest-reading-now = You are reading
guest-drafts-waiting = { $drafts ->
        [one] Your draft is waiting for you.
       *[other] Your { $drafts } drafts are waiting for you.
    }
guest-go-on-reading = Go on reading
guest-open-comment = Open the comment
guest-no-session-title = You aren’t reading as a guest here
guest-no-session = Open your own link to go on reading.
guest-menu = Menu for { $name }
guest-rename = Change your name
guest-rename-save = Save
guest-send-link = Send my link again
guest-link-sent = A new link is on its way to your email. The one before no longer works, and your other devices are signed out.
guest-link-not-sent = Your link couldn’t be sent. Try again in a moment.
guest-mentions-mail = Mail me when I am mentioned
guest-mentions-on = We’ll mail you when someone mentions you.
guest-mentions-off = We won’t mail you when someone mentions you any more.
guest-invite-again = The authors may invite me again
guest-invite-again-hint = They may invite you to read more of this work later. You can take it back at any time.
guest-invite-again-item = Authors may invite me again
guest-invite-again-on = The authors may invite you again.
guest-invite-again-off = The authors won’t invite you again.
guest-forget = Forget me
guest-forget-title = Leave and be forgotten?
guest-forget-hint = You leave this work as its guest. Your sessions end on every device, and your drafts are deleted. Your name and address are forgotten. Your comments stay with the authors, without your name, unless you delete them below. This cannot be undone.
guest-forget-confirm = Forget me
guest-forget-block = Don't invite me to this work again
guest-forget-block-hint = For this, only a fingerprint of your address is kept, never the address itself.
guest-forget-comments = Delete my comments
guest-forget-comments-hint = They then show as “Comment deleted”. Replies from others stay.
guest-forgotten-title = You are forgotten
guest-forgotten = Your name, your address and your drafts are gone.
guest-forget-nowhere = The link to forget you is not complete. Copy it from the mail once more, whole.
guest-consent-not-saved = That couldn’t be saved. Try again in a moment.
guest-leave = Leave on this device
guest-not-left = You couldn’t leave just now. Try again in a moment.
guest-not-you = Not you?
guest-shut-out-title = You can’t read this any more
guest-shut-out = The authors closed it to you. What you sent them stays with them.
guest-own-link-again = Joined on another device? Have your own link sent again
guest-own-link-again-email = The email you joined with
guest-own-link-again-hint = A new link goes to it. The old one stops working, and wherever it is still open, you are signed out.
guest-own-link-send = Send
guest-own-link-on-its-way = If you joined with that address, a new link is on its way.
unsubscribed-title = You get no more mails from { $instance }
unsubscribed-hint = Nobody can have this Weaveling instance mail you any more: no invitations, no mentions, no notices. Mails you ask for yourself, such as a code to sign in, still come.
unsubscribed-undo = Mail me again
unsubscribed-again-title = You get mails from { $instance } again
unsubscribed-again-hint = Invitations, mentions and notices reach you as before.
unsubscribed-redo = Stop the mails after all
unsubscribed-nowhere-title = This link doesn’t lead to anything
unsubscribed-nowhere = The link at the end of a mail stops the mails. Copy it from the mail once more, whole.
