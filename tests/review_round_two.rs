use app::http::handlers::auth::ResetLink;
use app::models::User;
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::{mail, task};
use serde_json::{Value, json};

const PASSWORD: &str = "correct horse battery";
const PUBLIC_URL: &str = "https://facedive.example";

fn platform() -> Application {
    app::testing::configure().with_env("FACEDIVE_MODE", "platform").create()
}

fn public_behind_a_proxy() -> Application {
    app::testing::configure()
        .with_env("APP_URL", PUBLIC_URL)
        .with_env("FACEDIVE_TRUSTED_PROXIES", "10.0.0.0/8")
        .create()
}

async fn ada() -> laravel::Result<User> {
    create!(User {
        name: "Ada",
        email: "ada@example.com",
        password: PASSWORD,
        timezone: "UTC"
    })
    .await
}

/// The whole Inertia page object, not only its props.
fn page(response: &TestResponse) -> Value {
    const OPENING: &str = r#"type="application/json">"#;
    let html = response.text();
    let start = html.find(OPENING).expect("an Inertia page") + OPENING.len();
    let end = html[start..].find("</script>").expect("a closed script") + start;

    serde_json::from_str(&html[start..end]).expect("page JSON")
}

#[laravel::test(app = platform)]
async fn the_sign_in_page_sign_in_and_sign_up_make_the_browser_forget_kept_pages(
    app: Application,
) -> laravel::Result<()> {
    // A session can end by itself; whoever lands on /login next must not see the last person's pages with Back.
    let login = app.get("/login").await;
    assert_eq!(page(&login)["clearHistory"], json!(true));

    ada().await?;
    let signed_in = app
        .post("/login")
        .form([("email", "ada@example.com"), ("password", PASSWORD)])
        .follow_redirects()
        .await;
    assert_eq!(page(&signed_in)["clearHistory"], json!(true));

    let signed_up = app
        .post("/register")
        .form([
            ("name", "Bob"),
            ("email", "bob@example.com"),
            ("password", PASSWORD),
            ("timezone", "UTC"),
        ])
        .follow_redirects()
        .await;
    assert_eq!(page(&signed_up)["clearHistory"], json!(true));

    Ok(())
}

#[laravel::test(app = public_behind_a_proxy)]
async fn the_reset_link_starts_with_the_configured_address_whatever_host_the_request_names(
    app: Application,
) -> laravel::Result<()> {
    ada().await?;
    let mail = mail::fake();

    app.post("/forgot-password")
        .with_ip([10, 0, 0, 1])
        .header("x-forwarded-host", "evil.test")
        .header("host", "also-evil.test")
        .form([("email", "ada@example.com")])
        .await
        .assert_redirect();

    for _ in 0..200 {
        if let Some(sent) = mail.queued::<ResetLink>().last() {
            let url = &sent.mailable().url;
            assert!(
                url.starts_with(&format!("{PUBLIC_URL}/reset-password#token=")),
                "the mailed link was {url}"
            );
            return Ok(());
        }
        task::sleep(10.milliseconds()).await;
    }

    panic!("no reset mail was queued");
}

#[laravel::test]
async fn the_calendar_says_when_it_was_loaded_and_a_week_change_does_not(app: Application) -> laravel::Result<()> {
    let user = ada().await?;
    app.freeze_time();

    let first = app.get("/calendar").acting_as(&user).await;
    let first_load = page(&first)["props"]["loadedAt"].clone();
    let second = app.get("/calendar").acting_as(&user).await;
    assert!(first_load.is_string(), "loadedAt was {first_load}");
    assert_ne!(
        first_load,
        page(&second)["props"]["loadedAt"],
        "two full loads at the same instant"
    );

    let first = first.assert_inertia();
    first.reload_only(&["weekStart"]).await.missing("loadedAt");

    Ok(())
}

#[laravel::test]
async fn a_done_list_cursor_before_the_database_can_hold_it_is_refused_not_a_server_error(
    app: Application,
) -> laravel::Result<()> {
    let user = ada().await?;

    app.get("/tasks/done?before=-377705023201000000.0190c0a0-0000-7000-8000-000000000000")
        .acting_as(&user)
        .header("accept", "application/json")
        .await
        .assert_unprocessable();

    Ok(())
}
