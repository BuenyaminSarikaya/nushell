mod fields;
mod history_;
mod history_delete;

pub use history_::History;
pub use history_delete::HistoryDelete;

// if more history formats are added, will need to reconsider this
#[cfg(feature = "sqlite")]
mod history_import;
#[cfg(feature = "sqlite")]
mod history_session;

#[cfg(feature = "sqlite")]
pub use history_import::HistoryImport;
#[cfg(feature = "sqlite")]
pub use history_session::HistorySession;
