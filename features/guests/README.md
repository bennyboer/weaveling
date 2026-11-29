# guests

This feature lets people outside a project read a reading copy and give feedback on it, through a link.

It exists only on a server with accounts. Without accounts nobody but the one person writing uses the server, so there is nobody to share a link with, and the routes do not exist.

**What it will hold**, as settled in [ROADMAP M18, slice 3](../../ROADMAP.md):

- **`Link`**, a link to one subject, for now a reading copy, made by an owner or an author of its project. The feature names what a link leads to its **subject** (`SubjectDTO`, written `reading_copy:{id}`, as feedback writes its subjects), so links to characters or locations later need no new routes. It keeps what it is for, its token, how many may join through it at most, the digest of the password it asks, and whether it was withdrawn. The token is kept as it is, so the link can be copied again; whoever reads the database reads the copies' text anyway.
- **`Guest`**, whoever joined through a link: a person without an account, with the name they gave, perhaps an email address, and the digest of their personal link; or an account outside the project. A guest may be shut out.

**Built so far: the links' routes, answered from memory.** *G1, 2026-11-29.* Nothing is kept yet: the links made are held in memory while the server runs, so the client can be built and tried against them. `// TODO G2` marks where `Link` takes over, with owners and authors alone allowed.

- **`GET /api/guests/links?subject=reading_copy:{copy}`** lists a subject's links (`LinkDTO`): the newest first, those withdrawn after all that still work. A withdrawn link has no token any more, as it leads nowhere.
- **`POST /api/guests/links`** (`MakeLinkRequest`: the subject, what the link is for, at most how many may join, a password) answers `201` with the link.
- **`POST /api/guests/links/{link}/withdrawn`** withdraws it for good and answers `204`, however often it is asked; an unknown link is `404 not-found`.

**In the client**, the menu of what may be done with a copy offers **Share…** to an owner or an author of the project, signed in (`Roles::may_share_by_link`), first and above renaming, extending and deleting; the menu shows for whoever may do any of it, each seeing only what they may. The dialog lists the four newest links that work, each with how many joined, of how many if it is limited, whether it asks a password, and when it was made; **Show all** unfolds the rest, those withdrawn last. **Copy link** copies the address it leads to, `/r/{token}`. **Withdraw** asks first, and a withdrawn link keeps its place without anything to copy. **New link** shows, in place of the list, what it is for, anyone or at most how many may join, and a password, said to be passed on at once as it is not shown again. On a phone it is a dialog like any other, as tall as what it holds.

**Crates:** `contract` (`SubjectDTO`, `LinkDTO`, `MakeLinkRequest`, `LinksOnQuery`) · `adapters/rest` (the routes, answered from memory) · `wiring` (`GuestsFeature`, assembled with the accounts).
