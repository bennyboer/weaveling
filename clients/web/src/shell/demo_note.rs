#[cfg(feature = "in-page")]
mod in_page;
#[cfg(not(feature = "in-page"))]
mod served;

#[cfg(feature = "in-page")]
pub use in_page::DemoNote;
#[cfg(not(feature = "in-page"))]
pub use served::DemoNote;
