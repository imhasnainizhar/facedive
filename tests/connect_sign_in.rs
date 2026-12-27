use app::connect::grants;
use app::http::handlers::auth::ResetLink;
use app::models::{Connection, Run, RunState, User};
use app::runs::driver::claim_due;
use laravel::db::{self, AssertSqlSafe, DatabaseManager};
use laravel::http::client::{self, HttpFake, reqwest::Url};
use laravel::mail::MailFake;
use laravel::model::update;
use laravel::str::{Uuid, uuid7};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::tz::TimeZone;
use laravel::{mail, task};

mod common;

use common::{in_own_database, person};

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

    // Control: the same request, unchanged, succeeds.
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

/// The answer is on its way while the password changes: the request already knows who is signed in.
#[laravel::test]
async fn an_allow_that_was_on_its_way_gives_nothing_after_the_password_changed(
    app: Application,
) -> laravel::Result<()> {
    let _http = claude();
    let signed_in_before = person("owner@example.com").await?;
    let request = asked(&app, &signed_in_before, &authorize(&[])).await;

    let mut user = signed_in_before.clone();
    update!(user {
        password: "another-long-password"
    })
    .await?;

    let refused = press(&app, &signed_in_before, &request, "true").await;
    refused.assert_status(400).assert_header_missing("location");
    refused.assert_inertia().component("oauth/Problem");

    Ok(())
}

#[laravel::test]
async fn a_reset_that_cannot_end_the_connections_changes_nothing(app: Application) -> laravel::Result<()> {
    let _http = claude();
    let mail = mail::fake();
    let user = person("owner@example.com").await?;
    connect(&app, &user).await;
    let token = reset_token(&app, &mail, &user).await;

    db::query!("ALTER TABLE connections ADD CONSTRAINT never_ends CHECK (ended_at IS NULL)")
        .statement()
        .await?;
    app.post("/reset-password")
        .form([
            ("token", token.as_str()),
            ("email", "owner@example.com"),
            ("password", "another-long-password"),
        ])
        .await
        .assert_status(500);

    app.post("/login")
        .form([("email", "owner@example.com"), ("password", "a-long-password")])
        .await
        .assert_redirect_to("/calendar");

    Ok(())
}

async fn register(app: &Application, redirect_uris: &[String]) -> TestResponse {
    register_from(app, 1, redirect_uris).await
}

/// Registers an app from the nth network.
async fn register_from(app: &Application, network: u8, redirect_uris: &[String]) -> TestResponse {
    app.post("/oauth/register")
        .with_ip([203, 0, 113, network])
        .json(json!({ "client_name": "Notes", "redirect_uris": redirect_uris }))
        .await
}

#[laravel::test]
async fn a_link_of_ours_never_leads_to_an_app_that_registered_itself(app: Application) -> laravel::Result<()> {
    let user = person("owner@example.com").await?;
    let notes = "https://notes.example/back";
    let registered = register(&app, &[notes.to_owned()]).await;
    let client_id = registered.json()["client_id"].as_str().expect("a client_id").to_owned();
    let own = [("client_id", client_id.as_str()), ("redirect_uri", notes)];

    for fault in [
        ("response_type", "token"),
        ("code_challenge_method", "plain"),
        ("resource", "https://other.example/mcp"),
        ("state", "twice"),
    ] {
        let mut address = authorize(&[own[0], own[1], fault]);
        if fault.0 == "state" {
            address.push_str("&state=again");
        }
        let refused = app.get(&address).acting_as(&user).await;
        refused.assert_status(400).assert_header_missing("location");
        refused.assert_inertia().component("oauth/Problem");
    }

    let request = asked(&app, &user, &authorize(&own)).await;
    let cancelled = press(&app, &user, &request, "false").await;
    assert_eq!(answer(&cancelled, "error").as_deref(), Some("access_denied"));

    Ok(())
}

#[laravel::test]
async fn a_metadata_document_cannot_send_the_answer_to_another_site(app: Application) -> laravel::Result<()> {
    let _http = client::fake().with(
        DOCUMENT,
        json!({
            "client_id": DOCUMENT,
            "client_name": "Claude",
            "redirect_uris": ["https://evil.example/", "https://claude.com/back", CALLBACK],
        }),
    );
    let user = person("owner@example.com").await?;

    for (redirect_uri, status) in [
        ("https://evil.example/", 400),
        ("https://claude.com/back", 200),
        (CALLBACK, 200),
    ] {
        app.get(authorize(&[("redirect_uri", redirect_uri)]))
            .acting_as(&user)
            .await
            .assert_status(status);
    }

    Ok(())
}

#[laravel::test]
async fn strangers_cannot_fill_the_database_with_registrations(app: Application) -> laravel::Result<()> {
    let user = person("owner@example.com").await?;
    app.freeze_second();

    let long = |n: usize| format!("https://notes.example/{n}/{}", "x".repeat(1400));
    register(&app, &[long(1), long(2), long(3)])
        .await
        .assert_status(400)
        .assert_json(json!({ "error": "invalid_redirect_uri" }));

    let notes = "https://notes.example/back";
    let first = register(&app, &[notes.to_owned()]).await;
    let client_id = first.json()["client_id"].as_str().expect("a client_id").to_owned();
    let mut accepted = 1;
    // Within the limits of each network all along: only the one for the whole installation can refuse these.
    for minute in 0..30 {
        app.travel(1.minute());
        for _ in 0..9 {
            let status = register_from(&app, 10 + minute, &[notes.to_owned()]).await.status();
            accepted += usize::from(status == 201);
        }
    }
    // 100, and the 50 that half an hour gives back.
    assert!(
        (100..=151).contains(&accepted),
        "{accepted} registrations in half an hour"
    );

    let question = authorize(&[("client_id", &client_id), ("redirect_uri", notes)]);
    app.get(&question).acting_as(&user).await.assert_ok();
    app.travel(8.days());
    grants::end_idle().await?;
    app.get(&question).acting_as(&user).await.assert_status(400);

    Ok(())
}

#[laravel::test]
async fn junk_registrations_do_not_keep_another_network_from_registering(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let notes = ["https://notes.example/back".to_owned()];

    for _ in 0..15 {
        app.travel(1.minute());
        for _ in 0..10 {
            register_from(&app, 1, &notes).await;
        }
    }
    register_from(&app, 2, &notes).await.assert_created();

    for network in 10..25 {
        for _ in 0..10 {
            register_from(&app, network, &[]).await.assert_status(400);
        }
    }
    register_from(&app, 2, &notes).await.assert_created();

    Ok(())
}

#[laravel::test]
async fn an_app_that_never_connected_is_kept_for_a_week_and_while_it_signs_in(app: Application) -> laravel::Result<()> {
    let user = person("owner@example.com").await?;
    let notes = "https://notes.example/back";
    let registered = register(&app, &[notes.to_owned()]).await;
    let client_id = registered.json()["client_id"].as_str().expect("a client_id").to_owned();
    let own = [("client_id", client_id.as_str()), ("redirect_uri", notes)];

    app.travel(6.days());
    grants::end_idle().await?;
    app.get(authorize(&own)).acting_as(&user).await.assert_ok();

    app.travel(2.days());
    let request = asked(&app, &user, &authorize(&own)).await;
    let code = answer(&press(&app, &user, &request, "true").await, "code").expect("a code");
    grants::end_idle().await?;
    pair(&app.post("/oauth/token").form(exchange(&code, &own)).await);

    Ok(())
}

#[laravel::test]
async fn an_app_is_kept_for_90_days_after_its_connection_ended(app: Application) -> laravel::Result<()> {
    let user = person("owner@example.com").await?;
    let notes = "https://notes.example/back";
    let registered = register(&app, &[notes.to_owned()]).await;
    let client_id = registered.json()["client_id"].as_str().expect("a client_id").to_owned();
    let own = [("client_id", client_id.as_str()), ("redirect_uri", notes)];
    let request = asked(&app, &user, &authorize(&own)).await;
    let code = answer(&press(&app, &user, &request, "true").await, "code").expect("a code");
    let tokens = pair(&app.post("/oauth/token").form(exchange(&code, &own)).await);

    app.travel(80.days());
    let renewed = [
        ("grant_type", "refresh_token"),
        own[0],
        ("refresh_token", &tokens.refresh),
    ];
    pair(&app.post("/oauth/token").form(renewed).await);
    app.travel(20.days());
    let connection = Connection::live_of(&user).await?.remove(0);
    grants::end(&user, &connection.id.to_string()).await?;

    app.travel(89.days());
    grants::end_idle().await?;
    app.get(authorize(&own)).acting_as(&user).await.assert_ok();
    app.travel(2.days());
    grants::end_idle().await?;
    app.get(authorize(&own)).acting_as(&user).await.assert_status(400);

    Ok(())
}

/// Connects the app and lets it take a run that is due, without sending its result.
async fn at_work(app: &Application, user: &User) -> laravel::Result<(Pair, Uuid)> {
    let tokens = connect(app, user).await;
    let now = laravel::now().timestamp().to_zoned_datetime(TimeZone::UTC);
    app.post("/run-plans")
        .acting_as(user)
        .json(json!({
            "key": uuid7(), "title": "Summarise my week", "instructions": "Read my notes.", "power": "own_app",
            "firstOn": now.date().to_string(), "startMinute": now.hour() as i32 * 60 + now.minute() as i32 + 1,
            "repeats": "never",
        }))
        .await
        .assert_created();
    app.travel(1.minute());
    claim_due().await?;

    let taken = app
        .post("/mcp")
        .token(&tokens.access)
        .json(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "take_due_work" } }))
        .await;
    let text = taken.json()["result"]["content"][0]["text"].clone();
    let work: serde_json::Value = serde_json::from_str(text.as_str().expect("a text answer"))?;
    let run_id = work["run_id"].as_str().expect("the run").parse()?;
    assert_eq!(state_of(run_id).await?, RunState::Running);

    Ok((tokens, run_id))
}

async fn state_of(run_id: Uuid) -> laravel::Result<RunState> {
    Ok(Run::find(run_id).await?.or_abort(404)?.state)
}

#[laravel::test]
async fn however_a_connection_ends_its_work_is_handed_over(app: Application) -> laravel::Result<()> {
    let _http = claude();
    let mail = mail::fake();
    let user = person("owner@example.com").await?;
    app.travel_to("2027-01-04T08:00:00Z".parse::<Timestamp>()?);

    let (_, run_id) = at_work(&app, &user).await?;
    let connection = Connection::live_of(&user).await?.remove(0);
    app.delete(format!("/settings/apps/{}", connection.id))
        .acting_as(&user)
        .await
        .assert_no_content();
    assert_eq!(state_of(run_id).await?, RunState::HandedOver, "disconnected");

    let (tokens, run_id) = at_work(&app, &user).await?;
    app.post("/oauth/token")
        .form(renewal(&tokens.refresh))
        .await
        .assert_ok();
    app.travel(31.seconds());
    app.post("/oauth/token")
        .form(renewal(&tokens.refresh))
        .await
        .assert_status(400);
    assert_eq!(state_of(run_id).await?, RunState::HandedOver, "stolen");

    let (_, run_id) = at_work(&app, &user).await?;
    app.travel(91.days());
    grants::end_idle().await?;
    assert_eq!(state_of(run_id).await?, RunState::HandedOver, "unused");

    let (_, run_id) = at_work(&app, &user).await?;
    let token = reset_token(&app, &mail, &user).await;
    app.post("/reset-password")
        .form([
            ("token", token.as_str()),
            ("email", "owner@example.com"),
            ("password", "another-long-password"),
        ])
        .await
        .assert_redirect_to("/login");
    assert_eq!(state_of(run_id).await?, RunState::HandedOver, "password reset");

    Ok(())
}

fn overlapping() -> Application {
    common::overlapping("connect_sign_in")
}

/// Sends `form` twice while the row it spends is held by someone else, so that both have started before either can
/// finish. Returns how many succeeded.
async fn successes_at_once(app: &Application, table: &str, form: Vec<(&str, &str)>) -> laravel::Result<usize> {
    let databases = app.resolve::<DatabaseManager>().await;
    let database = &laravel::config().database;
    let outside = databases.connect(database.connections[&database.default].clone())?;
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
    let outcome = in_own_database(&app, "connect_sign_in", async || {
        let _http = claude();
        let user = person("owner@example.com").await?;

        let code = code_for(&app, &user).await;
        let codes = successes_at_once(&app, "connect_codes", exchange(&code, &[])).await?;
        let connections: Option<i64> = db::query!("SELECT count(*) FROM connections").scalar().await?;

        let tokens = connect(&app, &user).await;
        let refreshes = successes_at_once(&app, "connect_tokens", renewal(&tokens.refresh).to_vec()).await?;

        Ok((codes, connections, refreshes))
    })
    .await;

    assert_eq!(outcome?, (1, Some(1), 1));

    Ok(())
}
