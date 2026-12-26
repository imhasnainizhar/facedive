use app::http::handlers::auth::ResetLink;
use app::models::User;
use laravel::mail::MailFake;
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::{mail, task};

const PASSWORD: &str = "correct horse battery";

fn behind_a_proxy() -> Application {
    app::testing::configure()
        .with_env("FACEDIVE_TRUSTED_PROXIES", "10.0.0.0/8, 192.0.2.7")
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

async fn sign_in(app: &Application, password: &str) -> TestResponse {
    app.post("/login")
        .form([("email", "ada@example.com"), ("password", password)])
        .await
}

/// The token of the reset mail, which is queued in the background.
async fn mailed_token(mail: &MailFake) -> String {
    for _ in 0..200 {
        if let Some(sent) = mail.queued::<ResetLink>().last() {
            let (_, rest) = sent.mailable().url.split_once("#token=").expect("a reset link");

            return rest.split_once('&').expect("the link's email").0.to_owned();
        }
        task::sleep(10.milliseconds()).await;
    }

    panic!("no reset mail was queued");
}

/// The whole Inertia page object, not only its props.
fn page(response: &TestResponse) -> serde_json::Value {
    const OPENING: &str = r#"type="application/json">"#;
    let html = response.text();
    let start = html.find(OPENING).expect("an Inertia page") + OPENING.len();
    let end = html[start..].find("</script>").expect("a closed script") + start;

    serde_json::from_str(&html[start..end]).expect("page JSON")
}

#[laravel::test]
async fn signing_out_makes_the_browser_forget_the_pages_it_kept(app: Application) -> laravel::Result<()> {
    ada().await?;
    let signed_in = sign_in(&app, PASSWORD).await;

    let calendar = app.get("/calendar").with_cookies_from(&signed_in).await;
    calendar.assert_header_contains("cache-control", "no-store");
    assert_eq!(page(&calendar)["encryptHistory"], true);

    let landing = app
        .post("/logout")
        .with_cookies_from(&signed_in)
        .follow_redirects()
        .await;
    let landing = page(&landing);
    assert_eq!(
        (&landing["component"], &landing["clearHistory"]),
        (&json!("Landing"), &json!(true))
    );

    Ok(())
}

#[laravel::test]
async fn a_reset_link_works_on_a_device_that_is_signed_in(app: Application) -> laravel::Result<()> {
    ada().await?;
    let signed_in = sign_in(&app, PASSWORD).await;

    app.get("/reset-password")
        .with_cookies_from(&signed_in)
        .await
        .assert_inertia()
        .component("auth/Reset");

    let mail = mail::fake();
    app.post("/forgot-password")
        .form([("email", "ada@example.com")])
        .await
        .assert_redirect();
    let token = mailed_token(&mail).await;
    let reset = app
        .post("/reset-password")
        .with_cookies_from(&signed_in)
        .form([
            ("token", token.as_str()),
            ("email", "ada@example.com"),
            ("password", "a brand new password"),
        ])
        .follow_redirects()
        .await;

    // The reset ends the session this browser had, so its kept pages must go too.
    let login = page(&reset);
    assert_eq!(
        (&login["component"], &login["clearHistory"]),
        (&json!("auth/Login"), &json!(true))
    );
    assert_eq!(
        login["props"]["flash"]["status"],
        "Your password has been changed. Sign in with the new one."
    );

    sign_in(&app, "a brand new password").await.assert_authenticated();

    Ok(())
}

#[laravel::test(app = behind_a_proxy)]
async fn behind_a_trusted_proxy_a_stranger_cannot_use_up_adas_sign_ins(app: Application) -> laravel::Result<()> {
    ada().await?;
    app.freeze_time();
    let attempt = async |from: [u8; 4], forwarded_for: &str, password: &str| {
        app.post("/login")
            .with_ip(from)
            .header("x-forwarded-for", forwarded_for)
            .form([("email", "ada@example.com"), ("password", password)])
            .await
    };

    for _ in 0..6 {
        attempt([10, 0, 0, 1], "203.0.113.9", "wrong password").await;
    }
    attempt([10, 0, 0, 1], "203.0.113.9", PASSWORD).await.assert_guest();
    // Ada comes through the second proxy, which hands her on to the first.
    attempt([10, 0, 0, 1], "198.51.100.4, 192.0.2.7", PASSWORD)
        .await
        .assert_authenticated();

    // An address that is not a trusted proxy cannot get new tries by naming a new address each time.
    for try_number in 0..6 {
        attempt([203, 0, 113, 50], &format!("198.51.100.{try_number}"), "wrong password").await;
    }
    attempt([203, 0, 113, 50], "198.51.100.200", PASSWORD)
        .await
        .assert_guest();

    Ok(())
}

#[laravel::test]
fn the_server_refuses_to_start_on_a_proxy_that_is_not_an_address() {
    let Err(refused) = app::testing::configure()
        .with_env("FACEDIVE_TRUSTED_PROXIES", "10.0.0.0/8,nginx")
        .try_create()
    else {
        panic!("a proxy that is not an address must stop the server");
    };

    let refused = format!("{refused:?}");
    assert!(
        refused.contains("FACEDIVE_TRUSTED_PROXIES") && refused.contains("nginx"),
        "{refused}"
    );
}
