# assets

This feature keeps the files in Weaveling that are not text. For now, these are only images. The first use is an account's picture. Later, ideas will hold images too.

**An `Asset` is whose it is, and what is known of its image.** An asset belongs either to a project or to an account. A project's asset can be read by everyone who may read the project. An account's asset can be seen by everyone who shares a project with that account. An asset is uploaded once, and it is deleted by an event.

Its `ImageInfo` stores:

- the original's `Format`, which is recognised by its bytes (JPEG, PNG, GIF or WebP),
- how wide and how high the original is,
- its `original_size`,
- the widths of the variants that were made from it.

`total_size` is every byte stored for the asset: the original plus all its variants. This is the number that counts against how much the installation may store. The messages about a project's asset name its project. The messages about an account's asset name no project.

**The original is never handed out.** It is only kept so that variants can be made from it. The original can hold private data: a photo from a phone, for example, records where it was taken. The variants are made at upload, and only they are shown. They are WebP images, or GIFs for an animated image.

**An upload is read as an image behind the `Images` port.** `WebpImages` in `adapters/images` implements this port. It is the only place where the image encoder is chosen. It works like this:

- The kind of image is recognised by its bytes: JPEG, PNG, GIF or WebP. Anything else, an SVG for example, is refused as not an image.
- An image is refused as too large if one side is longer than 16,384 pixels, or if it has more than fifty million pixels. For an animated GIF, the pixels of all its frames count together. This check happens after reading only the header. So a small file that claims to be a huge picture uses no memory.
- The image is turned upright, as its camera recorded.
- Variants are made in every width of 96, 192, 384, 768, 1,536 and 3,072 that is narrower than the image. The two narrow widths are for small pictures, such as an account's picture in the masthead (*added in slice 11c, 2026-11-14*); images uploaded before keep the variants they had. If the image is narrower than the widest of these, a variant in its own width is made too. A variant is never wider than the image. Each variant is made from the next wider one.
- The variants are encoded as WebP by `gamut-webp` at quality 75. They keep transparency only if the image has any.
- A GIF of more than one frame is animated, and `gamut-webp` writes no animations. So its original and its variants are written as GIFs, frame by frame. Each frame is shown as long as before, and the animation loops without end. `ImageInfo::animated` records this, and its variants are handed out as `image/gif`.

The widths are stored in the `ImageInfo`. `Prepared::total_size` counts the original and every variant. This work is slow. So the upload runs it on blocking threads beside the async runtime, and only for a few uploads at a time.

**The bytes are kept apart from the events.** They are stored behind the `Contents` port. Each stored piece is identified by its asset and by either `Original` or a variant's `Width`. There are three places to store them:

- in memory,
- in a folder: each asset gets a folder of its own. Each piece is first written next to its final name and then moved into place, so it is never read half-written.
- in the database: `asset_contents` on PostgreSQL.

In local mode, the pieces go into the data's own folder. On a server, they go into the database, unless the operator names a folder. A folder cannot take part in a transaction, so no write of pieces is part of a transaction. A piece is stored before the asset is recorded as uploaded. A piece is removed after the asset is recorded as deleted.

**One way in: `AssetsCore`.** It is one struct, but its methods live in files by job, under `core/src/assets/`: `uploading` (uploads and copies, and the limits they are checked against), `reading` (a project's assets, an asset and its content), `deleting` (deleting, sweeping an owner, and removing stray pieces), `operating` (an account's own limit and the storage overview, for operators), `own_uploads` (one's uploads and usage), `heard` (who may do what, names and tombstones, as other features told them) and `in_use` (what holds an asset in use).

- `upload_into` stores an image in a project for anyone who may write in that project. It refuses someone who may only read the project (`NotAnAuthor`), and someone who may not even read it (`ProjectNotThere`).
- `content` returns an image to anyone who may read it. It returns the narrowest variant that is at least as wide as asked. If there is no such variant, it returns the widest one. If no width is asked for, it returns the widest one. It never returns the original. A deleted asset, or one the caller may not see, is not found.
- `delete` records the asset as deleted, for anyone who may write where the asset is. Then it removes the asset's stored pieces. Deleting it again changes nothing.

Only the account itself may change or delete its own asset. Who may see it is described below.

**Limits are one notion.** A `Limit` is the most a `Bound` may hold, together with how much that bound holds now. A bound is an upload, the installation, an account or a project. `Limits` names the most for each bound. A bound is missing from it if it has no limit. An upload is refused by the first limit it would pass. The error is `LimitReached`, and it says which limit was passed, its maximum and how much that bound holds.

The upload's own limit is checked before anything is made from the upload. So an upload that is too large is not even read. The other limits are checked twice: once before any piece of the upload is stored, so an upload that cannot fit never takes up storage, not even for a moment, and again in the transaction that records the asset as uploaded, because another upload may have taken the room in between. They use what the catalog holds, and the installation's limit is checked first. What an account uploads counts against that account, wherever the upload goes. Without accounts, nobody is held to an account's limit.

**The catalog is written in the transaction that tells an asset uploaded or deleted,** and not by a listener afterwards, as in other features. So what each bound holds is never out of date when an upload is checked against it. On PostgreSQL, two uploads may be checked against the same total at the same time. The serializable transactions keep them apart, and one of them is tried again.

`asset_summaries` stores each asset's owner, uploader, format, size and how much it takes up. It exists in memory, on PostgreSQL and on SQLite. **`asset_usage` keeps a running total** for the installation, for each account and for each project. A total goes up when an asset is stored and goes down when an asset is removed. So the check of an upload reads three rows by their keys, instead of adding up every asset. Two uploads by different accounts into different projects only touch the same row for the installation's total.

**The limit an operator gives a single account is kept by the feature too,** in `AccountLimits`. It is stored in `asset_account_limits` on PostgreSQL and SQLite, and in memory. All three pass one shared conformance suite. An account without a limit of its own is held to the limit for every account. When its own limit is taken back, it is held to that general limit again. An upload by an account is checked against the account's own limit, instead of the limit for every account. This limit is read in the transaction that records the upload. Without accounts, there is no account limit to replace, so a given limit does not count.

**Who may do what is kept by the feature itself,** through [`access`](../../libraries/access/README.md). This data is stored in the assets' own database. Three listeners receive their messages through the inbox:

- `RememberRolesListener` receives the members' events (`founded`, `joined`, `role.changed`, `left`, `removed`, `disbanded`).
- `RememberTrashListener` receives when projects are put in the trash and restored.
- `RememberOperatorsListener` receives when accounts become operators, stop being operators, or are deleted.

A chore deletes old tombstones. If there are accounts, the core asks `AccessAuthorizer` who may do what. Without accounts, everyone is allowed. **An account's own asset is seen by the account and by whoever shares a project with it.** If there are no accounts, nobody sees it.

**The names of accounts and projects are kept by the feature too,** so that an operator can find what each account and project holds by its name. Two listeners receive their messages through the inbox:

- `RememberPeopleListener` receives sign-ups (both kinds) and account deletions.
- `RememberProjectNamesListener` receives when projects are started, renamed and deleted.

They store the people in the catalog's `asset_people`. Each has a version, so a message that arrives late changes nothing. A deletion puts a tombstone in place of the name. The same chore that deletes the access tombstones also deletes these.
The names of projects are kept through [`projects-support`](../../libraries/projects-support/README.md) (its name part, `ProjectParts` in the core). The catalog keeps only the text a project is searched by, in `asset_project_search`. It is written in the same transaction, made of the name kept once the message is heard. So an older name heard late leaves the newer one searchable, and a deleted project, with its tombstone, none. The core adds the names of projects to the storage overview and to the lists of uploads.

**The assets of a deleted project or account are deleted with it.** When `RememberProjectNamesListener` hears a project deleted, or `RememberPeopleListener` an account deleted, it queues a follow-up, `follow-up.asset.sweep-owner`, in the same transaction. `SweepAssetsOfDeletedOwnerListener` then runs `AssetsCore::sweep` for that owner. The sweep deletes the owner's assets as the system, 50 per transaction, and removes their stored bytes after each commit. An account's sweep only deletes its own images. What it uploaded into projects stays with the projects. Once assets can be referenced, the sweep will have to skip images that are still used somewhere (see the ROADMAP).

**The assets feature knows what uses each asset** (*slice 11b, 2026-11-14*).

- `AssetUses` stores each use: its `Purpose` (`AccountPicture` or `SceneImage`) and the `Holder` using it (an account or a scene). A holder uses a set of assets for each purpose. `keep_uses` replaces the whole set at a version of the holder. It changes nothing unless the version is newer than the stored one, so an older report arriving late changes nothing. An empty set lays a tombstone, which the tombstone chore removes later. On PostgreSQL and SQLite, `asset_use_holders` keeps each holder's version and tombstone (`gone_at`) by `(purpose, holder_kind, holder)`, and `asset_uses` keeps one row for each asset it uses. The memory store keeps the same in a map. All three pass one conformance suite.
- `RememberPicturesListener` receives `account.picture-changed` and `account.picture-removed`. Only an image of the account's own counts as its picture; any other id is not recorded. When the account asks for it (`drop_previous` or `drop`), the listener hands the core the image to drop, and the image is deleted, as the system, in the same transaction, if it is the account's own and nothing uses it any more. Its stored bytes are then removed by the daily chore for stray contents.
- When an account is deleted, `RememberPeopleListener` also ends the use of its picture.
- `RememberSceneImagesListener` receives `scene.assets-changed` and `scene.deleted` (*images in scenes, slice 3, 2026-11-15*). A scene tells the whole set of images it holds, at the version of its prose. The listener reads the scene's project from the message's context. It keeps only the images that belong to that project, as `SceneImage` uses of the scene. An image of another project, or an account's own image, is ignored. When a scene is deleted, its set is emptied at `LAST_VERSION`, the highest version every backend can store. So no late message can bring its uses back. The tombstone is laid at the message's time.
- `RememberReadingCopyImagesListener` receives `reading-copy.made`, `reading-copy.extended` and `reading-copy.deleted` (*a copy's figures for guests, 2026-12-03*). A copy never changes what it shows, so its making tells its images once (`reading-copy-image`, held by `reading_copy`); only images of the copy's own project are kept, as for a scene, and deleting the copy lets go of them for good, with a tombstone. So an image a reading copy shows is not deleted while the copy is there. Deleting the copy also forgets its guests (below). Its making and each extension also tell until when it is open, kept through [`readings-support`](../../libraries/readings-support/README.md) (its open part, `ReadingCopyParts` in the core), so a guest sees the copy's images only while it is open. Its deletion forgets that too and lays a `reading-copy` tombstone, so a making or an extension heard late brings nothing back.
- `LetGuestsSeeListener` (`assets-let-guests-see`, `guests_support::guest_access_listener!`) receives `guest.joined`, and the shared [guest access](../../libraries/guests-support/README.md) keeps who was let in to which reading copy, a guest without an account or an account that joined as itself, with a tombstone for each copy deleted, so a guest heard of only after their copy was deleted is let in nowhere; the tombstones are let go of by `forget-old-asset-tombstones`. *Since G7d, 2026-12-05, in place of `GuestReaders` and its `guest_readers` and `gone_reading_copies`.* A guest may see an image a reading copy they were let in to shows, and nothing else, and so may an account outside the project: `GET /api/assets/{id}/content` admits guests too (`&[SignedIn, Guest]`), every other route callers signed in alone; to a guest any other image is not there. A guest forgotten (`guest.forgotten`, *since G8f2, 2026-12-07*) sees none of the copy's images any more, unless they join it again after.
- **An asset in use is not deleted**, whoever asks: `DELETE /assets/{id}` refuses with `409 asset-in-use`. In the list of one's uploads, such an upload is not deletable, and `uses` says what it is used for. The client shows "In use as your account picture." An image that a scene holds is refused the same way, until no scene holds it any more.
- `GET /assets/{id}` returns the asset (`AssetDTO`) with its `uses`, for whoever may see it. A use names its purpose (`account-picture` or `scene-image`) and its holder (`{ "kind": "account" }` or `{ "kind": "scene" }`, with its `id`).
- The sweep of a deleted owner does not check uses yet. An account's own image is only used as its picture, and the account's deletion ends that use first. A project's image is only used by the project's own scenes, which are deleted with the project.

**Stored pieces that belong to no asset are removed once a day.** They are left behind if the process stops between deleting an asset and removing its bytes, or in the middle of a failed upload. The chore `forget-stray-asset-contents` lists the stored assets through `Contents::stored`, asks the catalog which of them it still holds (`held_of`), and removes the pieces of the others. It only touches assets whose id was made over an hour ago. An asset's id records when it was made, and an upload stores its pieces right after making the id, so an upload in progress is never touched.

**Pieces first, the event after.** An upload stores its original and its variants before the asset is recorded as uploaded, once it is known to fit the limits. If the upload is refused or fails, it removes them again. Uploads are prepared on blocking threads beside the async runtime, at most `PREPARED_AT_ONCE` at a time.

Events are stored by the [`eventsourcing`](../../libraries/eventsourcing) store, through the codec in `adapters/store`. `contract` holds the events other features may receive: `asset.uploaded` and `asset.deleted`. `adapters/messaging` publishes them through `message_for`. An upload message says:

- whose the asset is (a project's or an account's),
- its content type, its media type such as `image/png`, and its size in pixels,
- the original's size in bytes, and the size of everything stored for it together.

It does not say which widths were made. Only the feature itself hands out the variants. A snapshot is never published.

`wiring` assembles the feature with `assembled_assets(storage, context, Keeping { limits, folder })`. If the operator names a folder, the pieces are stored there. Otherwise they are stored where the data is: in memory, in PostgreSQL's `asset_contents`, or, with SQLite, in an `assets` folder next to its `assets.sqlite`, because SQLite does not store the pieces itself. The server assembles the feature next to the other features. `Adapters::keeping_assets` takes the `[assets]` section of `weaveling.toml` through `AssetSettings::keeping`. This holds an account to its limit only if there are accounts. `Adapters::assembled` keeps the defaults.

`adapters/rest` serves three routes under `/api`:

- `POST /assets?project=` stores the image, sent as the raw body, in a project. `POST /assets` without a project stores it as the signed-in account's own image (`AssetsCore::upload_as_own`). Such an image counts only against the installation and the account. Without accounts, this answers `403 asset-no-account`. The body is read up to the upload limit. If no upload limit is set, the body may even be larger than axum's default of two megabytes. The route answers `201` with an `AssetDTO` and its `ETag`.
- `GET /assets` lists what the signed-in account uploaded, both into projects and as its own images.
  - It lists fifty at a time.
  - `?sort=newest` is the default. `?sort=largest` is the other choice. Entries that are equal are ordered by their ids.
  - The next page is asked with `?after=` set to the page's `next`. This is a cursor made of the last listed asset's size, moment and id (`UploadsDTO`).
  - Each entry says whose the asset is, and the project's name as the assets feature received it. It also gives the picture, the size and the moment of upload, and whether the account may delete the asset. The account may always delete its own images. It may delete an image in a project only while it may write in that project, just as `DELETE` checks.
  - It is read by `uploads_of` on the catalog, with `UploadsOf::Account`. The indexes are `(uploader, total_size DESC, id)` and `(uploader, uploaded_at DESC, id)`.
  - `?type=image` lists only the uploads of that type, the first part of their media type (`AssetType`). Without it, every type is listed.
  - Without accounts, this answers `403 asset-no-account`. A wrong sort or cursor is refused as described below, and an unknown type as `400 asset-type-unknown`.
- `GET /assets/projects/{project}` lists the assets a project holds, the newest first, whoever uploaded them, for anyone who may read the project (`AssetsCore::assets_in`). The writing view asks it with `?type=image` when an image is put into a scene. It pages like `GET /assets`, fifty at a time with `?after=`, and answers `ProjectAssetsDTO` with each asset's id, content type, picture and moment of upload.
  The type is filtered by the catalog, not by the client, so every page is full whatever else the project holds. The catalog matches the formats of that type. Every format is an image today. It is read by `uploads_of` with `UploadsOf::Project`, on the index `(owner_kind, owner, uploaded_at DESC, id)`. Someone who may not read the project is told `404`, as if there were none.
- `POST /assets/{id}/copies?project=` copies an image into a project, so the project holds it as its own (`AssetsCore::copy_into`). The copy is made from the stored original, the way an upload is, so it is checked against the same limits and counts against the copying account. Whoever copies must be able to see the image, or it is `404`, and must be able to write in the project, or it is `403 not-an-author`. It answers `201` with the copy's `AssetDTO`. The writing view uses it when an image of one's own, or one from another project, is chosen for a scene.
- `GET /assets/{id}/content?width=` returns the narrowest variant that is at least as wide as asked, or else the widest. It is sent as `image/webp`, or as `image/gif` for an animated image, with `Cache-Control: private, max-age=31536000, immutable`, because an asset's pieces never change.
- `DELETE /assets/{id}` answers `204`.
- `PUT /assets/accounts/{account}/limit` with `{ "most": bytes }` gives an account a limit of its own. `DELETE` on the same route takes it back. Both answer `204`. Only an operator may use them, everyone else gets `403 not-an-operator`. The assets feature knows who is an operator from the accounts' messages, through `RememberOperatorsListener`. A limit larger than every backend can count, `MOST_COUNTED`, is refused with `422 asset-limit-uncountable`.
- `GET /assets/storage` tells an operator how much the instance holds and the most it may hold (`InstanceStorageDTO`).
- `GET /assets/storage/accounts` lists each account that uploaded something. For each account, it says how much it holds, the most it may hold, and whether that is its own limit.
- `GET /assets/storage/projects` lists each project. For each project, it says how much it holds, the most it may hold, and who its owners are.
- About these two lists:
  - Each entry has its name, and an account also has its address, as the assets feature received them. If the feature received none, they are missing.
  - Both list fifty at a time.
  - `?search=` lists only those whose name or address contains the term, ignoring case. A term of only spaces counts as no search. With a term, the names are searched first. A `CROSS JOIN` makes SQLite keep that order.
  - `?sort=most-used` is the default: the ones holding the most come first, and equal ones are ordered by their ids. `?sort=id` is the other choice.
  - The next page is asked with `?after=` set to the page's `next`. This is a cursor made of the last listed entry's total and id (`HeldMark`).
  - An unknown sort is `400 asset-sort-unknown`. A cursor that is not valid is `400 asset-cursor-invalid`. Someone who is not an operator gets `403 not-an-operator`.
  - They are read from the running totals, by `held_by` on the catalog. An index on `asset_usage (bound, total DESC, id)` keeps the ones holding the most quick to find. Someone who no longer holds anything is not listed. The owners are read from the assets' own `access`. Each owner comes with their name and email from `asset_people` (`people` on the catalog), or without them if the assets feature never heard them.
- `GET /assets/usage` tells the signed-in account how much its uploads take up, wherever they went, and the most they may take up. That maximum is either its own limit or the limit for every account. The answer is `UsageDTO { used, most }`. Without accounts, this answers `403 asset-no-account`.

A reached limit is `413 asset-limit-reached`. It names its `bound` (`upload`, `instance`, `account` or `project`), its `most`, and how much the bound holds, `used`. A refused image is `422`, with `asset-not-an-image`, `asset-image-unreadable` or `asset-image-too-large`. The client words each of these refusals in its own texts.

**Uploading is held back** (*since the limits, 2026-12-28*). One account adds `UPLOADING_ALLOWED` images an hour (100), uploads and copies together. The operator may allow another number over another stretch of time, as `uploading` in `[limits]`. Past that, `POST /api/assets` and `POST /api/assets/{id}/copies` answer `429 too-often` with `Retry-After` and `minutes` until the next stretch begins. An upload too large is refused first, so it is not counted. One refused later for what it holds, not an image or an image too large to read, still counts, as reading it was the work held back. The tries are counted in the feature's own [throttles](../../libraries/limits/README.md), by account and stretch. `forget-old-asset-tries` forgets them after a day. Without accounts nothing is counted.

**Its copy is rebuilt** (*rebuilds, 2026-12-30*). The chore `rebuild-asset-lists` keeps the rebuild of `asset-project-names`, the copy of the projects' names that `assets-remember-project-names` keeps. The copy may not read the projects' streams. So its rebuild asks the projects to tell every project again, and waits for them, as [projects-support](../../libraries/projects-support/README.md) describes. The listener `start-asset-rebuilds` starts a rebuild when an operator asks for one. `finish-asset-rebuilds` ends the copy's rebuild once every project was told again.
