//! The drafted week (BR-MEM-17 to 21). Whoever writes suggestions holds the person first (`store::hold`).

mod answer;
mod draft;
mod fit;
mod propose;

pub use answer::{SuggestionIds, SuggestionRange, accept, dismiss, open_between};
pub use draft::{Draft, DraftWeek, draft_of, draft_week};
pub use propose::{MAX_PROPOSED, ProposedTime, replace_earlier, suggest_times};
