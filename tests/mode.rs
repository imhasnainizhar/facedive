#[laravel::test]
fn the_server_refuses_to_start_on_an_unknown_mode() {
    let Err(refused) = app::testing::configure()
        .with_env("FACEDIVE_MODE", "hosted")
        .try_create()
    else {
        panic!("an unknown mode must stop the server");
    };

    assert!(refused.to_string().contains("FACEDIVE_MODE"), "{refused}");

    // Same app, valid values: it starts. So the refusal above is about the mode.
    for mode in ["platform", "self-host"] {
        assert!(
            app::testing::configure()
                .with_env("FACEDIVE_MODE", mode)
                .try_create()
                .is_ok()
        );
    }
}
