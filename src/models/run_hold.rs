use laravel::model::model;
use laravel::str::Uuid;

/// Money set aside for a run that is still working (BR-PLN-14).
#[model]
pub struct RunHold {
    #[key]
    pub run_id: Uuid,
    pub user_id: Uuid,
    pub micros: i64,
}
