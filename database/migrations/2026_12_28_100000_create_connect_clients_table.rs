use laravel::db::Transaction;

// An app that may ask to connect: registered by itself, or known by the address of its metadata document
// (docs/architecture/connector.md, "Client metadata documents"). `client_id` is what the app calls itself.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE connect_clients (
            id uuid PRIMARY KEY,
            client_id text NOT NULL,
            name text NOT NULL,
            redirect_uris jsonb NOT NULL,
            kind text NOT NULL,
            last_used_at timestamptz,
            fetched_at timestamptz,
            created_at timestamptz NOT NULL DEFAULT now(),
            CONSTRAINT connect_clients_client_id_unique UNIQUE (client_id),
            CONSTRAINT connect_clients_kind_valid CHECK (kind IN ('registered', 'document')),
            CONSTRAINT connect_clients_fetched_document CHECK ((kind = 'document') = (fetched_at IS NOT NULL)),
            CONSTRAINT connect_clients_name_length CHECK (char_length(name) BETWEEN 1 AND 80),
            CONSTRAINT connect_clients_redirect_uris_list CHECK (jsonb_typeof(redirect_uris) = 'array')
        )",
    )
    .statement()
    .await?;

    Ok(())
}
