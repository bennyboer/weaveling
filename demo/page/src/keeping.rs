use std::time::Duration;

use js_sys::Promise;
use snapshots::{Snapshot, Snapshots};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{IdbDatabase, IdbOpenDbRequest, IdbRequest, IdbTransaction, IdbTransactionMode};

const DATABASE: &str = "weaveling-demo";
const SHELF: &str = "snapshots";
const LATEST: &str = "latest";
const KEEPING: &str = "weaveling.demo.keeping";
const SETTLING: Duration = Duration::from_secs(1);

/// Whether the work is kept in this browser across reloads.
/// Until every store kept in memory joins the snapshots, only a test turns it on.
pub fn is_on() -> bool {
    // TODO: on for everyone once every store kept in memory joins the snapshots
    web_sys::window()
        .and_then(|window| window.local_storage().ok().flatten())
        .and_then(|storage| storage.get_item(KEEPING).ok().flatten())
        .is_some()
}

/// The snapshot kept last in this browser, if there is one it can read.
pub async fn recalled() -> Option<Snapshot> {
    let database = crate::keeping::opened().await.ok()?;
    let shelf = database
        .transaction_with_str(SHELF)
        .ok()?
        .object_store(SHELF)
        .ok()?;
    let written = crate::keeping::settled(&shelf.get(&JsValue::from_str(LATEST)).ok()?)
        .await
        .ok()?
        .as_string()?;

    serde_json::from_str(&written).ok()
}

/// Keeps a snapshot in this browser a moment after each change, for as long as the page is open.
/// Changes that come while one is written are kept with the next.
pub async fn keep_from_now_on(snapshots: Snapshots) {
    loop {
        snapshots.changed().await;
        runtime::sleep(SETTLING).await;
        let Ok(snapshot) = snapshots.taken().await else {
            continue;
        };
        _ = crate::keeping::written(&snapshot).await;
    }
}

async fn written(snapshot: &Snapshot) -> Result<(), JsValue> {
    let text =
        serde_json::to_string(snapshot).map_err(|why| JsValue::from_str(&why.to_string()))?;
    let database = crate::keeping::opened().await?;
    let writing = database.transaction_with_str_and_mode(SHELF, IdbTransactionMode::Readwrite)?;
    writing
        .object_store(SHELF)?
        .put_with_key(&JsValue::from_str(&text), &JsValue::from_str(LATEST))?;

    crate::keeping::completed(&writing).await
}

async fn opened() -> Result<IdbDatabase, JsValue> {
    let factory = web_sys::window()
        .ok_or("no window")?
        .indexed_db()?
        .ok_or("no IndexedDB")?;
    let opening: IdbOpenDbRequest = factory.open_with_u32(DATABASE, 1)?;
    let laying_out = Closure::once(move |event: web_sys::Event| {
        let made = event
            .target()
            .and_then(|target| target.dyn_into::<IdbRequest>().ok())
            .and_then(|request| request.result().ok())
            .and_then(|database| database.dyn_into::<IdbDatabase>().ok());
        if let Some(database) = made {
            _ = database.create_object_store(SHELF);
        }
    });
    opening.set_onupgradeneeded(Some(laying_out.as_ref().unchecked_ref()));
    let database = crate::keeping::settled(&opening).await?;
    opening.set_onupgradeneeded(None);

    database.dyn_into()
}

async fn settled(request: &IdbRequest) -> Result<JsValue, JsValue> {
    let answered = Promise::new(&mut |resolve, reject| {
        request.set_onsuccess(Some(&resolve));
        request.set_onerror(Some(&reject));
    });
    JsFuture::from(answered).await?;

    request.result()
}

async fn completed(writing: &IdbTransaction) -> Result<(), JsValue> {
    let done = Promise::new(&mut |resolve, reject| {
        writing.set_oncomplete(Some(&resolve));
        writing.set_onerror(Some(&reject));
        writing.set_onabort(Some(&reject));
    });
    JsFuture::from(done).await?;

    Ok(())
}
