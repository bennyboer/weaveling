use leptos::prelude::*;
use leptos::task;
use web_sys::Url;

use crate::shared::components::image::Image;

impl Image {
    /// The `<img>` of a blob address of the bytes the app in the page answers for its address.
    /// It stays empty until they are there, and the blob address is let go once the image is gone.
    pub fn shown(self) -> AnyView {
        let source = RwSignal::new(None::<String>);
        let address = self.address.clone();
        task::spawn_local(async move {
            let Some(blob) = crate::shared::networking::in_page::pictures::fetched(&address).await
            else {
                return;
            };
            let Ok(shown) = Url::create_object_url_with_blob(&blob) else {
                return;
            };
            if let Some(Some(unshown)) = source.try_set(Some(shown)) {
                let _ = Url::revoke_object_url(&unshown);
            }
        });
        on_cleanup(move || {
            if let Some(Some(shown)) = source.try_get_untracked() {
                let _ = Url::revoke_object_url(&shown);
            }
        });

        self.element().attr("src", move || source.get()).into_any()
    }
}
