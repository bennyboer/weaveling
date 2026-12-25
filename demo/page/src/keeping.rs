use std::cell::Cell;
use std::pin::pin;
use std::rc::Rc;
use std::time::Duration;

use js_sys::Promise;
use snapshots::{Snapshot, Snapshots};
use tokio::sync::Notify;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    BeforeUnloadEvent, IdbDatabase, IdbOpenDbRequest, IdbRequest, IdbTransaction,
    IdbTransactionMode,
};

const DATABASE: &str = "weaveling-demo";
const SHELF: &str = "snapshots";
const LATEST: &str = "latest";
const SETTLING: Duration = Duration::from_secs(1);

thread_local! {
    static UNKEPT: Cell<bool> = const { Cell::new(false) };
    static FORGETTING: Cell<bool> = const { Cell::new(false) };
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
/// Until a change is kept, the browser asks before the page is left.
/// Once the page is hidden, such as when the visitor turns to another tab or app,
/// a change is kept at once, as the page may be closed without asking.
pub async fn keep_from_now_on(snapshots: Snapshots) {
    let hidden = Rc::new(Notify::new());
    let _asking = crate::keeping::asking_before_leaving();
    let _telling = crate::keeping::telling_when_hidden(hidden.clone());
    loop {
        snapshots.changed().await;
        UNKEPT.set(true);
        crate::keeping::settling_unless_hidden(&hidden).await;
        let snapshot = snapshots.taken().await;
        _ = crate::keeping::written(&snapshot).await;
        UNKEPT.set(false);
    }
}

/// Forgets the work kept in this browser and reloads the page, so the demo starts afresh.
/// Nothing is kept any more from the moment it is asked, and the page is left without asking.
pub async fn forgotten_and_reloaded() {
    FORGETTING.set(true);
    _ = crate::keeping::forgotten().await;
    if let Some(window) = web_sys::window() {
        _ = window.location().reload();
    }
}

/// Has the browser ask before the page is left while a change is not kept yet.
/// The browser asks only for as long as what is returned is not dropped.
fn asking_before_leaving() -> Option<Closure<dyn FnMut(BeforeUnloadEvent)>> {
    let asking = Closure::new(move |leaving: BeforeUnloadEvent| {
        if UNKEPT.get() && !FORGETTING.get() {
            leaving.prevent_default();
            leaving.set_return_value("");
        }
    });
    web_sys::window()?
        .add_event_listener_with_callback("beforeunload", asking.as_ref().unchecked_ref())
        .ok()?;

    Some(asking)
}

/// Waits a moment for more changes to come, unless the page is or gets hidden.
async fn settling_unless_hidden(hidden: &Notify) {
    if crate::keeping::is_hidden() {
        return;
    }
    let settling = pin!(runtime::sleep(SETTLING));
    let hiding = pin!(hidden.notified());
    futures_util::future::select(settling, hiding).await;
}

/// Tells whoever waits that the page got hidden, for as long as what is returned is not dropped.
fn telling_when_hidden(hidden: Rc<Notify>) -> Option<Closure<dyn FnMut()>> {
    let telling = Closure::new(move || {
        if crate::keeping::is_hidden() {
            hidden.notify_waiters();
        }
    });
    web_sys::window()?
        .document()?
        .add_event_listener_with_callback("visibilitychange", telling.as_ref().unchecked_ref())
        .ok()?;

    Some(telling)
}

fn is_hidden() -> bool {
    web_sys::window()
        .and_then(|window| window.document())
        .is_some_and(|document| document.hidden())
}

async fn written(snapshot: &Snapshot) -> Result<(), JsValue> {
    let text =
        serde_json::to_string(snapshot).map_err(|why| JsValue::from_str(&why.to_string()))?;
    let database = crate::keeping::opened().await?;
    if FORGETTING.get() {
        return Ok(());
    }
    let writing = database.transaction_with_str_and_mode(SHELF, IdbTransactionMode::Readwrite)?;
    writing
        .object_store(SHELF)?
        .put_with_key(&JsValue::from_str(&text), &JsValue::from_str(LATEST))?;

    crate::keeping::completed(&writing).await
}

async fn forgotten() -> Result<(), JsValue> {
    let database = crate::keeping::opened().await?;
    let forgetting =
        database.transaction_with_str_and_mode(SHELF, IdbTransactionMode::Readwrite)?;
    forgetting
        .object_store(SHELF)?
        .delete(&JsValue::from_str(LATEST))?;

    crate::keeping::completed(&forgetting).await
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
