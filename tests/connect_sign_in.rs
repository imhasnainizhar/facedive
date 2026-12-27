use app::connect::grants;
use app::http::handlers::auth::ResetLink;
use app::models::User;
use laravel::config::database::ConnectionConfig;
use laravel::db::{self, AssertSqlSafe, DatabaseManager};
use laravel::http::client::{self, HttpFake, reqwest::Url};
use laravel::mail::MailFake;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::{mail, task};

mod common;

use common::person;

/// The pair printed in RFC 7636, appendix B.
const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";

const DOCUMENT: &str = "https://claude.ai/oauth/mcp-client.json";
const CALLBACK: &str = "https://claude.ai/api/mcp/auth_callback";

fn claude() -> HttpFake {
    client::fake().with(
        DOCUMENT,
        json!({ "client_id": DOCUMENT, "client_name": "Claude", "redirect_uris": [CALLBACK, "http://localhost/callback"] }),
    )
}

/// The authorize address of a correct request, with `changes` put in place of its own parameters.
fn authorize(changes: &[(&str, &str)]) -> String {
    let mut parameters = vec![
        ("client_id", DOCUMENT),
        ("redirect_uri", CALLBACK),
        ("response_type", "code"),
        ("code_challenge", CHALLENGE),
        ("code_challenge_method", "S256"),
        ("state", "a b+c"),
    ];
    parameters.retain(|(name, _)| changes.iter().all(|(changed, _)| changed != name));
    parameters.extend(changes);

    let mut url = Url::parse("http://localhost/oauth/authorize").expect("an address");
    url.query_pairs_mut().extend_pairs(parameters);

    format!("{}?{}", url.path(), url.query().expect("a query"))
}

/// What the app reads from the address its answer went to.
fn answer(response: &TestResponse, name: &str) -> Option<String> {
    let location = Url::parse(response.header("location").expect("a redirect")).expect("an address");

    location
        .query_pairs()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
}

async fn asked(app: &Application, user: &User, address: &str) -> String {
    let page = app.get(address).acting_as(user).await;
    page.assert_ok();

    page.assert_inertia()
        .prop("request")
        .and_then(|request| request.as_str())
        .expect("the request to send back")
        .to_owned()
}

async fn press(app: &Application, user: &User, request: &str, allow: &str) -> TestResponse {
    app.post("/oauth/authorize")
        .acting_as(user)
        .form([("request", request), ("allow", allow)])
        .await
}

async fn code_for(app: &Application, user: &User) -> String {
    let request = asked(app, user, &authorize(&[])).await;

    answer(&press(app, user, &request, "true").await, "code").expect("a code")
}

fn exchange<'a>(code: &'a str, changes: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
    let mut form = vec![
        ("grant_type", "authorization_code"),
        ("client_id", DOCUMENT),
        ("code", code),
        ("redirect_uri", CALLBACK),
        ("code_verifier", VERIFIER),
    ];
    form.retain(|(name, _)| changes.iter().all(|(changed, _)| changed != name));
    form.extend(changes);

    form
}

fn renewal(refresh_token: &str) -> [(&'static str, &str); 3] {
    [
        ("grant_type", "refresh_token"),
        ("client_id", DOCUMENT),
        ("refresh_token", refresh_token),
    ]
}

struct Pair {
    access: String,
    refresh: String,
}

fn pair(response: &TestResponse) -> Pair {
    response.assert_ok();
    let body = response.json();
    let text = |name: &str| body[name].as_str().expect("a token").to_owned();

    Pair {
        access: text("access_token"),
        refresh: text("refresh_token"),
    }
}

async fn connect(app: &Application, user: &User) -> Pair {
    let code = code_for(app, user).await;

    pair(&app.post("/oauth/token").form(exchange(&code, &[])).await)
}

/// The status /mcp answers a harmless message with: 200 for a live token, 401 for any other.
async fn knock(app: &Application, access: &str) -> u16 {
    app.post("/mcp")
        .header("authorization", format!("Bearer {access}"))
        .json(json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" }))
        .await
        .status()
        .as_u16()
}

/// The mail with the link is queued in the background, so wait for it.
async fn reset_token(app: &Application, mail: &MailFake, user: &User) -> String {
    app.post("/forgot-password")
        .form([("email", user.email.as_str())])
        .await
        .assert_redirect();

    for _ in 0..200 {
        if let Some(sent) = mail.queued::<ResetLink>().last() {
            let text = sent.text().expect("a plain text body");
            let (_, rest) = text.split_once("#token=").expect("a reset link");

            return rest.split_once('&').expect("the link's email").0.to_owned();
        }
        task::sleep(10.milliseconds()).await;
    }

    panic!("no reset mail was queued");
}

#[laravel::test]
async fn an_app_connects_after_the_person_signs_in_and_presses_allow(app: Application) -> laravel::Result<()> {
    let _http = claude();
    let user = person("owner@example.com").await?;
    let address = authorize(&[]);

    let guest = app.get(&address).await;
    guest.assert_redirect_to("/login");
    let signed_in = app
        .post("/login")
        .with_cookies_from(&guest)
        .form([("email", "owner@example.com"), ("password", "a-long-password")])
        .await;
    signed_in.assert_redirect_to(&address);

    let page = app.get(&address).with_cookies_from(&signed_in).await;
    page.assert_ok()
        .assert_header("content-security-policy", "frame-ancestors 'none'")
        .assert_header("x-frame-options", "DENY")
        .assert_inertia()
        .component("oauth/Authorize")
        .equals(
            "app",
            json!({ "name": "Claude", "host": "claude.ai", "verified": true }),
        )
        .equals("scopes", json!(["planner"]));

    let request = asked(&app, &user, &address).await;
    let allowed = press(&app, &user, &request, "true").await;
    allowed.assert_status(303);
    assert!(allowed.header("location").expect("a redirect").starts_with(CALLBACK));
    assert_eq!(answer(&allowed, "state").as_deref(), Some("a b+c"));
    let issuer = app.get("/.well-known/oauth-authorization-server").await.json()["issuer"].clone();
    assert_eq!(answer(&allowed, "iss").as_deref(), issuer.as_str());

    let code = answer(&allowed, "code").expect("a code");
    let first = pair(&app.post("/oauth/token").form(exchange(&code, &[])).await);
    assert_eq!(knock(&app, &first.access).await, 200);
    assert_eq!(
        knock(&app, &first.refresh).await,
        401,
        "a refresh token is no access token"
    );

    let second = pair(&app.post("/oauth/token").form(renewal(&first.refresh)).await);
    assert_eq!(knock(&app, &second.access).await, 200);

    let cancelled = press(&app, &user, &request, "false").await;
    assert_eq!(answer(&cancelled, "error").as_deref(), Some("access_denied"));
    assert_eq!(answer(&cancelled, "code"), None);

    Ok(())
}

/// Opens `address` the way the sign-in page follows a redirect: in the background, with the page's own asset version.
/// Without the version, Inertia itself asks for a full load as soon as the frontend is built.
async fn in_background(app: &Application, address: &str, signed_in: &TestResponse) -> TestResponse {
    let login = app.get("/login").await;
    let version = login.assert_inertia().page().version.clone();

    app.get(address)
        .with_cookies_from(signed_in)
        .header("x-inertia", "true")
        .header("x-inertia-version", version)
        .await
}

fn open_to_sign_up() -> Application {
    app::testing::configure()
        .with_env("FACEDIVE_OPEN_SIGNUP", "true")
        .create()
}

#[laravel::test(app = open_to_sign_up)]
async fn signing_up_on_the_way_returns_to_the_apps_question(app: Application) {
    let _http = claude();
    let address = authorize(&[]);
    let sign_up = |email| {
        [
            ("name", "Ada"),
            ("email", email),
            ("password", "a-long-password"),
            ("timezone", "UTC"),
        ]
    };

    let guest = app.get(&address).await;
    let signed_up = app
        .post("/register")
        .with_cookies_from(&guest)
        .form(sign_up("owner@example.com"))
        .await;
    signed_up.assert_redirect_to(&address);
    in_background(&app, &address, &signed_up)
        .await
        .assert_status(409)
        .assert_header("x-inertia-location", &address);

    app.post("/register")
        .with_session(json!({ "url": { "intended": "https://evil.example/oauth/authorize" } }))
        .form(sign_up("guest@example.com"))
        .await
        .assert_redirect_to("/calendar");
}

/// Over plain http no browser says which site a form came from, so the form's own token is all that tells.
#[laravel::test]
async fn only_the_consent_pages_own_form_is_an_answer(app: Application) -> laravel::Result<()> {
    let _http = claude();
    person("owner@example.com").await?;
    let address = authorize(&[]);

    let guest = app.get(&address).await;
    let signed_in = app
        .post("/login")
        .with_cookies_from(&guest)
        .form([("email", "owner@example.com"), ("password", "a-long-password")])
        .await;
    // The sign-in page follows the redirect in the background, with the old token still in the document's head.
    in_background(&app, &address, &signed_in)
        .await
        .assert_status(409)
        .assert_header("x-inertia-location", &address);

    let page = app.get(&address).with_cookies_from(&signed_in).await;
    let html = page.text();
    let (_, rest) = html
        .split_once(r#"<meta name="csrf-token" content=""#)
        .expect("the token in the head");
    let (token, _) = rest.split_once('"').expect("the token's end");
    let props = page.assert_inertia();
    let request = props
        .prop("request")
        .and_then(|request| request.as_str())
        .expect("the request");

    for (token, status) in [("made up", 403), (token, 303)] {
        app.post("/oauth/authorize")
            .with_cookies_from(&signed_in)
            .header("sec-fetch-site", "cross-site")
            .form([("request", request), ("allow", "true"), ("_token", token)])
            .await
            .assert_status(status);
    }

    Ok(())
}

#[laravel::test]
async fn a_stolen_code_is_worth_nothing_without_what_the_app_kept(app: Application) -> laravel::Result<()> {
    let _http = claude();
    let user = person("owner@example.com").await?;
    let code = code_for(&app, &user).await;

    for (change, error) in [
        (
            ("code_verifier", "a-verifier-someone-made-up-0123456789-abcdefgh"),
            "invalid_grant",
        ),
        (("redirect_uri", "http://localhost/callback"), "invalid_grant"),
        (("resource", "https://other.example/mcp"), "invalid_target"),
    ] {
        let refused = app.post("/oauth/token").form(exchange(&code, &[change])).await;
        refused.assert_status(400).assert_json(json!({ "error": error }));
    }

    // Nothing but the changed field was wrong.
    pair(&app.post("/oauth/token").form(exchange(&code, &[])).await);

    Ok(())
}

#[laravel::test]
async fn an_answer_never_goes_to_an_address_the_app_did_not_give(app: Application) -> laravel::Result<()> {
    let _http = claude();
    let user = person("owner@example.com").await?;
    let twice = format!("{}&redirect_uri=https%3A%2F%2Fevil.example%2F", authorize(&[]));

    for address in [
        authorize(&[("redirect_uri", "https://evil.example/")]),
        authorize(&[("redirect_uri", &format!("{CALLBACK}/more"))]),
        authorize(&[("redirect_uri", &format!("{CALLBACK}?next=https://evil.example"))]),
        authorize(&[("redirect_uri", "https://claude.ai:8443/api/mcp/auth_callback")]),
        authorize(&[("redirect_uri", "http://localhost@evil.example/callback")]),
        twice,
        authorize(&[("client_id", "nobody"), ("response_type", "token")]),
        authorize(&[("client_id", "no\0body")]),
    ] {
        let refused = app.get(&address).acting_as(&user).await;
        refused.assert_status(400).assert_header_missing("location");
        refused.assert_inertia().component("oauth/Problem");
    }

    // An app on the person's own computer gets another port each time, and anyone there can wait for the answer.
    let own_computer = app
        .get(authorize(&[("redirect_uri", "http://localhost:3118/callback")]))
        .acting_as(&user)
        .await;
    own_computer.assert_inertia().equals(
        "app",
        json!({ "name": "Claude", "host": "localhost", "verified": false }),
    );

    Ok(())
}

#[laravel::test]
async fn a_token_for_another_server_is_refused_back_at_the_app(app: Application) -> laravel::Result<()> {
    let _http = claude();
    let user = person("owner@example.com").await?;

    for (change, error) in [
        (("resource", "https://other.example/mcp"), "invalid_target"),
        (("code_challenge_method", "plain"), "invalid_request"),
        (("code_challenge", ""), "invalid_request"),
    ] {
        let refused = app.get(authorize(&[change])).acting_as(&user).await;
        assert!(refused.header("location").expect("a redirect").starts_with(CALLBACK));
        assert_eq!(answer(&refused, "error").as_deref(), Some(error));
        assert_eq!(answer(&refused, "state").as_deref(), Some("a b+c"));
        assert!(answer(&refused, "iss").is_some());
    }

    Ok(())
}

#[laravel::test]
async fn a_code_or_refresh_token_used_twice_ends_the_connection(app: Application) -> laravel::Result<()> {
    let _http = claude();
    let user = person("owner@example.com").await?;
    app.freeze_second();

    let code = code_for(&app, &user).await;
    let by_code = pair(&app.post("/oauth/token").form(exchange(&code, &[])).await);
    let spent = connect(&app, &user).await;
    let by_refresh = pair(&app.post("/oauth/token").form(renewal(&spent.refresh)).await);

    // Up to 30 seconds it is an answer that got lost: refused, and the connection lives.
    app.travel(30.seconds());
    let lost = app.post("/oauth/token").form(exchange(&code, &[])).await;
    lost.assert_status(400).assert_json(json!({ "error": "invalid_grant" }));
    let lost = app.post("/oauth/token").form(renewal(&spent.refresh)).await;
    lost.assert_status(400).assert_json(json!({ "error": "invalid_grant" }));
    assert_eq!(knock(&app, &by_code.access).await, 200);
    assert_eq!(knock(&app, &by_refresh.access).await, 200);

    app.travel(1.second());
    app.post("/oauth/token")
        .form(exchange(&code, &[]))
        .await
        .assert_status(400);
    assert_eq!(knock(&app, &by_code.access).await, 401);
    assert_eq!(
        knock(&app, &by_refresh.access).await,
        200,
        "another connection of the same app"
    );

    app.post("/oauth/token")
        .form(renewal(&spent.refresh))
        .await
        .assert_status(400);
    assert_eq!(knock(&app, &by_refresh.access).await, 401);
    app.post("/oauth/token")
        .form(renewal(&by_refresh.refresh))
        .await
        .assert_status(400);

    Ok(())
}

#[laravel::test]
async fn codes_and_tokens_stop_working_in_time(app: Application) -> laravel::Result<()> {
    let _http = claude();
    let user = person("owner@example.com").await?;
    app.freeze_second();

    let late = code_for(&app, &user).await;
    app.travel(60.seconds());
    app.post("/oauth/token")
        .form(exchange(&late, &[]))
        .await
        .assert_status(400);

    let tokens = connect(&app, &user).await;
    app.travel(59.minutes());
    assert_eq!(knock(&app, &tokens.access).await, 200);
    app.travel(1.minute());
    assert_eq!(knock(&app, &tokens.access).await, 401);

    app.travel(89.days());
    let renewed = pair(&app.post("/oauth/token").form(renewal(&tokens.refresh)).await);
    app.travel(90.days());
    app.post("/oauth/token")
        .form(renewal(&renewed.refresh))
        .await
        .assert_status(400);

    Ok(())
}

#[laravel::test]
async fn connections_unused_for_90_days_end_and_used_ones_stay(app: Application) -> laravel::Result<()> {
    let _http = claude();
    let user = person("owner@example.com").await?;
    connect(&app, &user).await;
    let used = connect(&app, &user).await;

    app.travel(89.days());
    let used = pair(&app.post("/oauth/token").form(renewal(&used.refresh)).await);
    app.travel(2.days());

    assert_eq!(grants::end_idle().await?, 1);
    // Cleaning up must leave the live connection its token and its app.
    pair(&app.post("/oauth/token").form(renewal(&used.refresh)).await);

    Ok(())
}

#[laravel::test]
async fn a_password_reset_ends_every_connection_and_unspent_code(app: Application) -> laravel::Result<()> {
    let _http = claude();
    let mail = mail::fake();
    let user = person("owner@example.com").await?;
    let neighbour = person("neighbour@example.com").await?;
    let tokens = connect(&app, &user).await;
    let others = connect(&app, &neighbour).await;
    let unspent = code_for(&app, &user).await;

    let token = reset_token(&app, &mail, &user).await;
    app.post("/reset-password")
        .form([
            ("token", token.as_str()),
            ("email", "owner@example.com"),
            ("password", "another-long-password"),
        ])
        .await
        .assert_redirect_to("/login");

    assert_eq!(knock(&app, &tokens.access).await, 401);
    app.post("/oauth/token")
        .form(renewal(&tokens.refresh))
        .await
        .assert_status(400);
    app.post("/oauth/token")
        .form(exchange(&unspent, &[]))
        .await
        .assert_status(400);
    assert_eq!(knock(&app, &others.access).await, 200);

    Ok(())
}

#[laravel::test]
async fn one_persons_question_cannot_be_answered_by_another(app: Application) -> laravel::Result<()> {
    let _http = claude();
    let user = person("owner@example.com").await?;
    let stranger = person("stranger@example.com").await?;
    let request = asked(&app, &user, &authorize(&[])).await;

    for (presser, request) in [(&stranger, request.as_str()), (&user, "made up")] {
        let refused = press(&app, presser, request, "true").await;
        refused.assert_status(400).assert_header_missing("location");
    }

    Ok(())
}

#[laravel::test]
async fn a_metadata_document_is_believed_only_from_its_own_address(app: Application) -> laravel::Result<()> {
    let user = person("owner@example.com").await?;
    let document =
        |client_id: &str| json!({ "client_id": client_id, "client_name": "Claude", "redirect_uris": [CALLBACK] });
    let mut large = document("https://claude.ai/large.json");
    large["padding"] = "x".repeat(64 * 1024).into();

    let http = client::fake()
        .with("https://claude.ai/other.json", document(DOCUMENT))
        .with(
            "https://claude.ai/moved.json",
            client::response()
                .status(302)
                .header("location", "https://claude.ai/good.json")
                .json(document("https://claude.ai/moved.json")),
        )
        .with("https://claude.ai/large.json", large)
        .with("https://claude.ai/good.json", document("https://claude.ai/good.json"))
        .with("*", |request: &client::Request| {
            json!({ "client_id": request.url(), "client_name": "Claude", "redirect_uris": [CALLBACK] })
        });
    let status = async |client_id: &str| {
        let address = authorize(&[("client_id", client_id)]);

        app.get(address).acting_as(&user).await.status().as_u16()
    };

    for elsewhere in [
        "https://evil.example/client.json",
        "https://claude.ai.evil.example/client.json",
        "https://claude.ai@evil.example/client.json",
        "https://claude.ai:8443/client.json",
        "http://claude.ai/client.json",
        "https://169.254.169.254/latest/meta-data",
    ] {
        assert_eq!(status(elsewhere).await, 400, "{elsewhere}");
    }
    http.assert_nothing_sent();

    for unusable in ["other", "moved", "large"] {
        let client_id = format!("https://claude.ai/{unusable}.json");
        assert_eq!(status(&client_id).await, 400, "{unusable}");
    }

    assert_eq!(status("https://claude.ai/good.json").await, 200);
    let sent = http.sent().len();
    assert_eq!(status("https://claude.ai/good.json").await, 200);
    assert_eq!(http.sent().len(), sent, "a document is kept for a day");

    Ok(())
}

#[laravel::test]
async fn an_app_that_registers_cannot_pass_for_claude(app: Application) -> laravel::Result<()> {
    let user = person("owner@example.com").await?;

    for unsafe_address in [
        "http://evil.example/",
        "javascript:alert(1)",
        "https://evil.example/#here",
        "http://localhost.evil.example/",
    ] {
        app.post("/oauth/register")
            .json(json!({ "client_name": "Notes", "redirect_uris": ["https://notes.example/back", unsafe_address] }))
            .await
            .assert_status(400)
            .assert_json(json!({ "error": "invalid_redirect_uri" }));
    }

    let registered = app
        .post("/oauth/register")
        .json(json!({ "client_name": "\u{202E}Cla\u{200B}ude\n", "redirect_uris": ["https://notes.example/back"] }))
        .await;
    registered.assert_created();
    let client_id = registered.json()["client_id"].as_str().expect("a client_id").to_owned();

    app.get(authorize(&[
        ("client_id", &client_id),
        ("redirect_uri", "https://notes.example/back"),
    ]))
    .acting_as(&user)
    .await
    .assert_inertia()
    .equals(
        "app",
        json!({ "name": "Claude", "host": "notes.example", "verified": false }),
    );

    Ok(())
}

/// The shared test database runs a whole test on one connection, where no two requests can overlap. This test gets a
/// database of its own.
fn own_database() -> String {
    format!("facedive_sign_in_{}", std::process::id())
}

fn database_url(database: &str) -> String {
    let base = std::env::var("FACEDIVE_TEST_DATABASE_URL")
        .unwrap_or_else(|_| "postgres://facedive@127.0.0.1:5432/facedive_test".to_owned());

    format!("{}/{database}", base.rsplit_once('/').expect("a database URL").0)
}

fn overlapping() -> Application {
    app::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing"),
            ("CACHE_STORE", "memory"),
            ("SESSION_DRIVER", "memory"),
            ("QUEUE_CONNECTION", "sync"),
            ("INERTIA_SSR", "false"),
            ("FACEDIVE_MODE", "self-host"),
        ])
        .with_env("DATABASE_URL", database_url(&own_database()))
        .create()
}

/// Sends `form` twice while the row it spends is held by someone else, so that both have started before either can
/// finish. Returns how many succeeded.
async fn successes_at_once(app: &Application, table: &str, form: Vec<(&str, &str)>) -> laravel::Result<usize> {
    let databases = app.resolve::<DatabaseManager>().await;
    let outside = databases.connect(ConnectionConfig::new(database_url(&own_database())))?;
    let mut hold = outside.begin().await?;
    hold.query(AssertSqlSafe(format!("SELECT 1 FROM {table} FOR UPDATE")))
        .select()
        .await?;

    let let_go_once_both_wait = async {
        for _ in 0..500 {
            let waiting: Option<i64> = outside
                .query(
                    "SELECT count(*) FROM pg_stat_activity
                     WHERE datname = current_database() AND wait_event_type = 'Lock'",
                )
                .scalar()
                .await?;
            if waiting >= Some(2) {
                return hold.commit().await;
            }
            task::sleep(10.milliseconds()).await;
        }

        panic!("the two requests never overlapped");
    };
    let (one, two, released) = task::join!(
        app.post("/oauth/token").form(form.clone()),
        app.post("/oauth/token").form(form),
        let_go_once_both_wait,
    );
    released?;

    Ok([one, two].iter().filter(|response| response.status() == 200).count())
}

#[laravel::test(app = overlapping)]
async fn two_uses_at_once_give_one_success(app: Application) -> laravel::Result<()> {
    let databases = app.resolve::<DatabaseManager>().await;
    let admin = databases.connect(ConnectionConfig::new(database_url("postgres")))?;
    admin
        .query(AssertSqlSafe(format!("CREATE DATABASE {}", own_database())))
        .statement()
        .await?;
    app.command("migrate").await.assert_successful();

    let outcome = async {
        let _http = claude();
        let user = person("owner@example.com").await?;

        let code = code_for(&app, &user).await;
        let codes = successes_at_once(&app, "connect_codes", exchange(&code, &[])).await?;
        let connections: Option<i64> = db::query!("SELECT count(*) FROM connections").scalar().await?;

        let tokens = connect(&app, &user).await;
        let refreshes = successes_at_once(&app, "connect_tokens", renewal(&tokens.refresh).to_vec()).await?;

        Ok::<_, laravel::Error>((codes, connections, refreshes))
    }
    .await;

    admin
        .query(AssertSqlSafe(format!("DROP DATABASE {} WITH (FORCE)", own_database())))
        .statement()
        .await?;

    assert_eq!(outcome?, (1, Some(1), 1));

    Ok(())
}
