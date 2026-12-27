use laravel::model::model;
use laravel::str::Uuid;

/// Money set aside for a run that is still working (BR-PLN-14).
#[model]
pub struct RunHold {
    #[key]
    pub run_id: Uuid,
    pub user_id: Uuid,
    pub micros: i64,
    /// Set aside after the month under way had ended, so none of what that month keeps for runs is for this one.
    #[default]
    pub credits_only: bool,
}
