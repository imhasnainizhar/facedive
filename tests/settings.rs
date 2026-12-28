use app::models::{Accent, Plan, User};
use laravel::testing::prelude::*;

#[laravel::test]
async fn only_the_seven_accents_are_stored(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let choose = async |accent: &str| {
        app.patch("/settings/appearance")
            .acting_as(&user)
            .json(json!({ "accent": accent }))
            .await
    };

    choose("purple")
        .await
        .assert_ok()
        .assert_exact_json(json!({ "accent": "purple" }));
    choose("teal").await.assert_unprocessable().assert_invalid(&["accent"]);

    assert_eq!(User::find_or_fail(user.id).await?.accent, Accent::Purple);

    Ok(())
}

#[laravel::test]
async fn account_changes_the_name_and_time_zone_but_never_the_plan_or_email(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.patch("/settings/account")
        .acting_as(&user)
        .json(json!({
            "name": "Grace",
            "timezone": "asia/tokyo",
            "plan": "pro",
            "email": "other@example.com",
        }))
        .await
        .assert_ok()
        .assert_json(json!({ "user": { "name": "Grace", "timezone": "Asia/Tokyo", "email": user.email } }));

    app.patch("/settings/account")
        .acting_as(&user)
        .json(json!({ "timezone": "Mars/Olympus" }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["timezone"]);

    let stored = User::find_or_fail(user.id).await?;
    assert_eq!(
        (stored.name.as_str(), stored.timezone.as_str()),
        ("Grace", "Asia/Tokyo")
    );
    assert_eq!((stored.plan, stored.email), (Plan::Basic, user.email));

    Ok(())
}

#[laravel::test]
async fn a_signed_out_person_cannot_change_settings(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.patch("/settings/appearance")
        .json(json!({ "accent": "pink" }))
        .await
        .assert_unauthorized();
    app.patch("/settings/account")
        .json(json!({ "name": "Mallory" }))
        .await
        .assert_unauthorized();

    let stored = User::find_or_fail(user.id).await?;
    assert_eq!((stored.accent, stored.name), (Accent::White, user.name));

    Ok(())
}
