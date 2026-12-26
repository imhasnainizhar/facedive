use app::agent::providers;
use app::models::{AiKey, Provider, User};
use laravel::cache;
use laravel::http::client;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;

const ANTHROPIC: &str = "api.anthropic.com/v1/models*";
const OPENAI: &str = "api.openai.com/v1/models*";
const GOOGLE: &str = "generativelanguage.googleapis.com/v1beta/models*";

fn anthropic_models(ids: &[&str]) -> serde_json::Value {
    let data: Vec<_> = ids
        .iter()
        .enumerate()
        .map(|(age, id)| json!({ "id": id, "display_name": format!("Name of {id}"), "created_at": format!("2026-0{}-01T00:00:00Z", 9 - age) }))
        .collect();
    json!({ "data": data, "has_more": false })
}

fn openai_models(ids: &[&str]) -> serde_json::Value {
    json!({ "data": ids.iter().map(|id| json!({ "id": id, "created": 1_700_000_000 })).collect::<Vec<_>>() })
}

async fn save(app: &Application, user: &User, provider: &str, key: &str) -> TestResponse {
    app.put(format!("/settings/ai/keys/{provider}"))
        .acting_as(user)
        .json(json!({ "key": key }))
        .await
}

async fn the_key_of(user: &User, provider: Provider) -> laravel::Result<Option<AiKey>> {
    AiKey::of(user.id, provider).await
}

#[laravel::test]
async fn a_refused_key_is_not_saved_and_an_unreachable_provider_keeps_the_old_key(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    {
        let http = client::fake().with(ANTHROPIC, anthropic_models(&["claude-opus-5-5"]));
        save(&app, &user, "anthropic", "  sk-ant-old-1111\n")
            .await
            .assert_ok()
            .assert_json(json!({ "provider": { "id": "anthropic", "connected": true, "lastFour": "1111" } }));
        http.assert_sent(|request| request.has_header("x-api-key", "sk-ant-old-1111"));
    }

    {
        let _http = client::fake().with(ANTHROPIC, 401);
        save(&app, &user, "anthropic", "sk-ant-bad-2222")
            .await
            .assert_unprocessable()
            .assert_invalid(&["key"]);
    }
    {
        let _http = client::fake().with(ANTHROPIC, client::failed_connection());
        save(&app, &user, "anthropic", "sk-ant-new-3333")
            .await
            .assert_status(502);
    }
    let kept = the_key_of(&user, Provider::Anthropic)
        .await?
        .expect("the old key stays");
    assert_eq!(
        (kept.secret.as_str(), kept.last_four.as_str()),
        ("sk-ant-old-1111", "1111")
    );

    // Google says 400 for a bad key, and it must travel in a header, never in the address.
    let http = client::fake().with(
        GOOGLE,
        client::response()
            .status(400)
            .json(json!({ "error": "API_KEY_INVALID" })),
    );
    app.put("/settings/ai/keys/google")
        .acting_as(&user)
        .json(json!({ "key": "g-bad-4444", "baseUrl": "http://169.254.169.254" }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["key"]);
    http.assert_sent_count(1);
    http.assert_sent(|request| {
        request.has_header("x-goog-api-key", "g-bad-4444")
            && request.url().starts_with("https://generativelanguage.googleapis.com/")
            && !request.url().contains("g-bad-4444")
    });
    assert!(the_key_of(&user, Provider::Google).await?.is_none());

    Ok(())
}

#[laravel::test]
async fn the_secret_is_in_no_response(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let _http = client::fake().with(ANTHROPIC, anthropic_models(&["claude-opus-5-5"]));

    let mut bodies = vec![
        save(&app, &user, "anthropic", "sk-ant-SECRET-9876")
            .await
            .assert_ok()
            .text()
            .to_owned(),
    ];
    bodies.push(
        app.get("/settings/ai")
            .acting_as(&user)
            .await
            .assert_ok()
            .text()
            .to_owned(),
    );
    bodies.push(
        app.delete("/settings/ai/keys/anthropic")
            .acting_as(&user)
            .await
            .assert_ok()
            .text()
            .to_owned(),
    );
    for body in &bodies {
        assert!(!body.contains("SECRET"), "{body}");
    }
    assert!(bodies[0].contains("9876"));

    Ok(())
}

#[laravel::test]
async fn models_that_cannot_chat_are_left_out_and_new_names_stay(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let _http = client::fake()
        .with(
            OPENAI,
            openai_models(&[
                "gpt-6.2-sol",
                "gpt-7-quark",
                "text-embedding-3-large",
                "whisper-1",
                "gpt-image-2",
                "omni-moderation-latest",
                "gpt-realtime",
                "gpt-4o-transcribe",
                "gpt-4o-search-preview",
                "gpt-3.5-turbo-instruct",
            ]),
        )
        .with(
            GOOGLE,
            json!({ "models": [
                { "name": "models/gemini-4-hydrogen", "displayName": "Gemini 4 Hydrogen", "supportedGenerationMethods": ["generateContent"] },
                { "name": "models/text-embedding-9", "displayName": "Embedding", "supportedGenerationMethods": ["embedContent"] },
            ] }),
        );

    save(&app, &user, "openai", "sk-oai-1234").await.assert_ok();
    save(&app, &user, "google", "g-key-5678").await.assert_ok();

    let listed = providers::models(&user).await?;
    let ids: Vec<_> = listed.models.iter().map(|model| model.id.as_str()).collect();
    assert_eq!(ids, ["gpt-6.2-sol", "gpt-7-quark", "gemini-4-hydrogen"]);
    assert_eq!(listed.models[2].name, "Gemini 4 Hydrogen");
    assert!(listed.failed.is_empty());

    Ok(())
}

#[laravel::test]
async fn the_default_is_preferred_then_moves_to_another_provider_and_finally_to_none(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let _http = client::fake()
        .with(
            ANTHROPIC,
            anthropic_models(&["claude-sonnet-5-6", "claude-opus-5-5", "claude-haiku-5-5"]),
        )
        .with(OPENAI, openai_models(&["gpt-5-old", "gpt-6-luna"]));

    save(&app, &user, "anthropic", "sk-ant-1111")
        .await
        .assert_ok()
        .assert_json(
            json!({ "model": { "provider": "anthropic", "id": "claude-opus-5-5", "name": "Name of claude-opus-5-5" } }),
        );
    // A second key does not take the default away.
    let user = User::find_or_fail(user.id).await?;
    save(&app, &user, "openai", "sk-oai-2222")
        .await
        .assert_ok()
        .assert_json(json!({ "model": { "id": "claude-opus-5-5" } }));

    let user = User::find_or_fail(user.id).await?;
    app.delete("/settings/ai/keys/anthropic")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_json(json!({ "provider": { "id": "anthropic", "connected": false, "lastFour": null }, "model": { "provider": "openai", "id": "gpt-6-luna" } }));

    let user = User::find_or_fail(user.id).await?;
    app.delete("/settings/ai/keys/openai")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_json(json!({ "model": null }));
    let stored = User::find_or_fail(user.id).await?;
    assert_eq!(
        (stored.ai_provider, stored.ai_model, stored.ai_model_name),
        (None, None, None)
    );

    Ok(())
}

#[laravel::test]
async fn one_provider_down_does_not_hide_the_models_of_the_others(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    {
        let _http = client::fake()
            .with(ANTHROPIC, anthropic_models(&["claude-opus-5-5"]))
            .with(OPENAI, openai_models(&["gpt-6-luna"]));
        save(&app, &user, "anthropic", "sk-ant-1111").await.assert_ok();
        save(&app, &user, "openai", "sk-oai-2222").await.assert_ok();
    }
    cache::flush().await?;

    let _http = client::fake()
        .with(ANTHROPIC, client::failed_connection())
        .with(OPENAI, openai_models(&["gpt-6-luna"]));
    let listed = providers::models(&user).await?;

    assert_eq!(
        listed.models.iter().map(|model| model.id.as_str()).collect::<Vec<_>>(),
        ["gpt-6-luna"]
    );
    assert_eq!(listed.failed.len(), 1);
    assert_eq!(listed.failed[0].provider, Provider::Anthropic);

    Ok(())
}

#[laravel::test]
async fn a_default_can_be_any_name_of_one_to_120_characters_for_a_connected_provider(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let choose = async |provider: &str, id: &str| {
        app.patch("/settings/ai")
            .acting_as(&user)
            .json(json!({ "provider": provider, "id": id }))
            .await
    };

    choose("anthropic", "claude-opus-5-5")
        .await
        .assert_unprocessable()
        .assert_invalid(&["provider"]);

    let _http = client::fake().with(ANTHROPIC, anthropic_models(&["claude-opus-5-5"]));
    save(&app, &user, "anthropic", "sk-ant-1111").await.assert_ok();

    choose("anthropic", " claude-not-listed ")
        .await
        .assert_ok()
        .assert_exact_json(
            json!({ "model": { "provider": "anthropic", "id": "claude-not-listed", "name": "claude-not-listed" } }),
        );
    choose("anthropic", &"x".repeat(120)).await.assert_ok();
    choose("anthropic", &"x".repeat(121))
        .await
        .assert_unprocessable()
        .assert_invalid(&["id"]);
    choose("anthropic", "   ").await.assert_unprocessable();

    Ok(())
}
