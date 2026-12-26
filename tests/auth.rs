use app::http::handlers::auth::ResetLink;
use app::models::User;
use laravel::mail::MailFake;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::{mail, task};

const PASSWORD: &str = "correct horse battery";

fn platform() -> Application {
    app::testing::configure().with_env("FACEDIVE_MODE", "platform").create()
}

async fn person(email: &str) -> laravel::Result<User> {
    create!(User {
        name: "Ada",
        email,
        password: PASSWORD,
        timezone: "UTC"
    })
    .await
}

fn sign_up(email: &str) -> [(&'static str, String); 4] {
    [
        ("name", "Ada".to_owned()),
        ("email", email.to_owned()),
        ("password", PASSWORD.to_owned()),
        ("timezone", "Europe/Paris".to_owned()),
    ]
}

/// Ask for a reset link and return it. The mail is queued in the background, so wait for it.
async fn reset_link(app: &Application, mail: &MailFake, email: &str) -> String {
    app.post("/forgot-password")
        .form([("email", email)])
        .await
        .assert_redirect();

    for _ in 0..200 {
        if let Some(sent) = mail.queued::<ResetLink>().last() {
            let text = sent.text().expect("a plain text body");
            let start = text.find("http").expect("a reset link");

            return text[start..].lines().next().expect("a reset link").to_owned();
        }
        task::sleep(10.milliseconds()).await;
    }

    panic!("no reset mail was queued");
}

async fn reset_token(app: &Application, mail: &MailFake, email: &str) -> String {
    let link = reset_link(app, mail, email).await;
    let (_, rest) = link.split_once("/reset-password#token=").expect("a reset link");

    rest.split_once('&').expect("the link's email").0.to_owned()
}

#[laravel::test(app = platform)]
async fn a_mixed_case_sign_up_can_sign_in(app: Application) {
    app.post("/register")
        .form(sign_up("  Ada@Example.COM "))
        .await
        .assert_redirect_to("/calendar");

    app.post("/login")
        .form([("email", "ada@example.com"), ("password", PASSWORD)])
        .await
        .assert_redirect_to("/calendar")
        .assert_authenticated();
}

#[laravel::test(app = platform)]
async fn an_email_in_another_case_is_a_form_error_even_when_sign_ups_race(app: Application) {
    let (one, two) = task::join!(
        app.post("/register").form(sign_up("ada@example.com")),
        app.post("/register").form(sign_up("ADA@example.com")),
    );

    let refused = if one.header("location").is_some_and(|to| to.ends_with("/calendar")) {
        two
    } else {
        one
    };
    refused.assert_invalid_messages(&[("email", "already has an account")]);
    app.assert_database_count("users", 1).await;
}

#[laravel::test]
async fn only_one_of_two_first_sign_ups_owns_a_self_hosted_installation(app: Application) {
    task::join!(
        app.post("/register").form(sign_up("ada@example.com")),
        app.post("/register").form(sign_up("bob@example.com")),
    );

    app.assert_database_count("users", 1).await;
}

#[laravel::test]
async fn a_closed_sign_up_is_refused_when_posted_directly(app: Application) -> laravel::Result<()> {
    person("owner@example.com").await?;

    app.post("/register")
        .form(sign_up("late@example.com"))
        .await
        .assert_invalid_messages(&[("email", "Sign-up is closed")])
        .assert_guest();
    app.assert_database_count("users", 1).await;

    Ok(())
}

#[laravel::test]
async fn the_session_from_before_the_sign_in_stays_signed_out(app: Application) -> laravel::Result<()> {
    person("ada@example.com").await?;
    let before = app.get("/login").await;

    let after = app
        .post("/login")
        .with_cookies_from(&before)
        .form([("email", "ada@example.com"), ("password", PASSWORD)])
        .await;

    app.get("/")
        .with_cookies_from(&after)
        .await
        .assert_redirect_to("/calendar");
    app.get("/").with_cookies_from(&before).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn a_failed_sign_in_does_not_say_whether_the_email_exists(app: Application) -> laravel::Result<()> {
    person("ada@example.com").await?;

    for email in ["ada@example.com", "nobody@example.com"] {
        let response = app
            .post("/login")
            .json(json!({ "email": email, "password": "wrong password" }))
            .await;

        response.assert_unprocessable().assert_exact_json(json!({
            "message": "Email or password is incorrect",
            "errors": { "email": ["Email or password is incorrect"] },
        }));
    }

    Ok(())
}

#[laravel::test]
async fn after_five_failures_even_the_right_password_waits_out_the_minute(app: Application) -> laravel::Result<()> {
    person("ada@example.com").await?;
    app.freeze_time();
    let attempt = async |password: &str| {
        app.post("/login")
            .form([("email", "ada@example.com"), ("password", password)])
            .await
    };

    for _ in 0..5 {
        attempt("wrong password").await.assert_invalid(&["email"]);
    }

    attempt(PASSWORD).await.assert_guest();
    app.travel(50.seconds());
    attempt(PASSWORD).await.assert_guest();
    app.travel(11.seconds());
    attempt(PASSWORD).await.assert_authenticated();

    Ok(())
}

#[laravel::test]
async fn a_reset_link_works_once(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    person("ada@example.com").await?;
    let token = reset_token(&app, &mail, "ada@example.com").await;
    let reset = async |password: &str| {
        app.post("/reset-password")
            .form([
                ("token", token.as_str()),
                ("email", "Ada@example.com"),
                ("password", password),
            ])
            .await
    };

    reset("the first new password").await.assert_redirect_to("/login");
    reset("the second new password").await.assert_invalid(&["email"]);

    app.post("/login")
        .form([("email", "ada@example.com"), ("password", "the first new password")])
        .await
        .assert_authenticated();

    Ok(())
}

#[laravel::test]
async fn the_reset_token_never_appears_in_an_address_a_browser_requests(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    person("ada@example.com").await?;
    let link = reset_link(&app, &mail, "ada@example.com").await;
    let token = reset_token(&app, &mail, "ada@example.com").await;

    let (requested, _) = link.split_once('#').expect("the token behind #");
    assert!(
        !requested.contains(&token),
        "the token is in the requested address: {requested}"
    );
    assert!(
        link.contains("&email=ada%40example.com"),
        "the email is encoded: {link}"
    );

    app.get("/reset-password").await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn a_reset_ends_the_sessions_opened_before_it(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    person("ada@example.com").await?;
    let elsewhere = app
        .post("/login")
        .form([("email", "ada@example.com"), ("password", PASSWORD), ("remember", "1")])
        .await;
    app.get("/")
        .with_cookies_from(&elsewhere)
        .await
        .assert_redirect_to("/calendar");

    let token = reset_token(&app, &mail, "ada@example.com").await;
    app.post("/reset-password")
        .form([
            ("token", token.as_str()),
            ("email", "ada@example.com"),
            ("password", "a brand new password"),
        ])
        .await
        .assert_redirect_to("/login");

    app.get("/").with_cookies_from(&elsewhere).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn signing_in_returns_to_the_page_asked_for_but_never_to_another_site(app: Application) -> laravel::Result<()> {
    person("ada@example.com").await?;
    let sign_in = [("email", "ada@example.com"), ("password", PASSWORD)];

    let asked = app.get("/settings/account").await;
    app.post("/login")
        .with_cookies_from(&asked)
        .form(sign_in)
        .await
        .assert_redirect_to("/settings/account");

    let site = laravel::url::to("/").trim_end_matches('/').to_owned();
    for foreign in [
        "https://evil.example/calendar".to_owned(),
        "//evil.example".to_owned(),
        format!("{site}.evil.example/"),
        format!("{site}@evil.example/"),
    ] {
        app.post("/login")
            .with_session(json!({ "url": { "intended": foreign } }))
            .form(sign_in)
            .await
            .assert_redirect_to("/calendar");
    }

    Ok(())
}
