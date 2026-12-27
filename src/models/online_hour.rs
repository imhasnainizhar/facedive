use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::civil::Date;

/// The hours of one day in which the person used Facedive.
///
/// The table's key is (`user_id`, `day`) and a model has one key only, so write with an upsert on both columns: `save`,
/// `update!` and `delete` on a row would reach every day of the person.
#[model]
pub struct OnlineHour {
    #[key]
    pub user_id: Uuid,
    pub day: Date,
    /// Bit 0 is the hour from midnight on the person's clock, bit 23 the last one.
    pub hours: i32,
}
