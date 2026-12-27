//! A plan sent with a token that has died since a member connected again.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

use app::config::integrations::Integrations;
use app::models::{SlackLink, SlackWorkspace, User};
use app::slack::link;
use app::slack::oauth::Grant;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;

static SENDING: AtomicBool = AtomicBool::new(false);
static CONNECTED: AtomicBool = AtomicBool::new(false);

/// Says the token was revoked, once `CONNECTED`.
fn slack_that_answers_late() -> Application {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let url = format!("http://{}", listener.local_addr().expect("an address"));
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream);
            let (mut first, mut line, mut length) = (String::new(), String::new(), 0);
            reader.read_line(&mut first).expect("a request");
            while reader.read_line(&mut line).expect("a header") > 2 {
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().expect("a length");
                }
                line.clear();
            }
            reader.read_exact(&mut vec![0; length]).expect("a body");
            SENDING.store(true, SeqCst);
            for _ in 0..500 {
                if CONNECTED.load(SeqCst) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            let answer = r#"{"ok":false,"error":"token_revoked"}"#;
            write!(
                reader.get_mut(),
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\
                 connection: close\r\n\r\n{answer}",
                answer.len()
            )
            .expect("an answer sent");
        }
    });

    app::testing::configure()
        .with_envs([
            ("SLACK_CLIENT_ID", "client-1"),
            ("SLACK_CLIENT_SECRET", "client-secret"),
            ("SLACK_SIGNING_SECRET", "signing-secret"),
            ("FACEDIVE_MODE", "self-host"),
        ])
        // Tests refuse APP_ENV=local, which the variable needs.
        .with_config(move |config, _| {
            config.section_mut::<Integrations>().slack_stand_in_url = url.parse().ok();
        })
        .create()
}

#[laravel::test(app = slack_that_answers_late)]
async fn an_old_token_does_not_mark_a_new_connection_lost(app: Application) -> laravel::Result<()> {
    app.travel_to("2027-01-04T07:00:00Z".parse::<Timestamp>()?);
    let user = User::factory().create().await?;
    let team = create!(SlackWorkspace {
        team_id: "T1",
        team_name: "Acme",
        bot_user_id: "B1",
        token: laravel::crypt::encrypt_string("xoxb-old")?,
        created_at: laravel::now().timestamp(),
    })
    .await?;
    create!(SlackLink {
        user_id: user.id,
        workspace_id: team.id,
        slack_user_id: "U1",
        plan_minute: Some(480_i16),
        plan_next_at: Some(laravel::now().timestamp()),
    })
    .await?;
    let grant = Grant {
        team_id: "T1".to_owned(),
        team_name: "Acme".to_owned(),
        bot_user_id: "B1".to_owned(),
        token: "xoxb-new".to_owned(),
        slack_user_id: "U1".to_owned(),
        rotates: false,
    };
    app.travel_to("2027-01-04T08:00:00Z".parse::<Timestamp>()?);

    let (ticked, connected) = laravel::task::join!(app.tick("slack-plan"), async {
        while !SENDING.load(SeqCst) {
            laravel::task::sleep(10.milliseconds()).await;
        }
        let connected = link::connect(&user, &grant).await;
        CONNECTED.store(true, SeqCst);
        connected
    });
    let _ = ticked;
    connected?;

    let link = SlackLink::query()
        .filter(SlackLink::user_id.eq(user.id))
        .first()
        .await?
        .expect("still linked");
    assert_eq!(link.trouble, None);

    Ok(())
}
