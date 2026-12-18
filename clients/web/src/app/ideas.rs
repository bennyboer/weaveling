use leptos::IntoView;
use leptos::prelude::*;

use crate::app::project_page;
use crate::blocks;
use crate::ideas::pool::{Pool, PoolProps};
use crate::shell::Viewing;
use crate::speech;

#[component]
pub fn IdeasPage() -> impl IntoView {
    project_page::project_page(Viewing::Ideas, |project| {
        blocks::page_within(
            "ideas-page",
            speech::said("ideas"),
            None,
            (),
            blocks::card("listed", Pool(PoolProps { project })),
        )
    })
}
