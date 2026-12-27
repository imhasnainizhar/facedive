Rev: 2 | Updated: 2026-12-27

# The connector: MCP server and sign-in for apps

Serves rules/connector.md. General conventions are in interface-contract.md. Self-host only until plans exist: on the platform every address here answers 404.

## Shape
```
app ─ POST /mcp, no token ─► 401 + where to sign in ─► /.well-known/... ─► /oauth/register (or a known client address)
app ─ browser ─► GET /oauth/authorize ─► person presses Allow ─► back to the app with a code ─► POST /oauth/token
app ─ POST /mcp, Bearer token ─► connection ─► tool ─► planner ─► tasks, events, ai_changes (source: this connection)
```
| Module | Owns |
|---|---|
| `src/connect/clients.rs` | who is asking: registration, client metadata documents, allowed return addresses |
| `src/connect/grants.rs` | codes, tokens, refresh, ending a connection |
| `src/connect/protocol.rs` | JSON-RPC and both MCP eras; knows no tools |
| `src/connect/tools.rs` | the tools an app sees: names, descriptions, hints, dispatch |
| `src/agent/actions.rs` | what the chat agent's and the connector's tools share: reading arguments, dates, doing the change and recording it for a `Source` |
| `src/http/handlers/{oauth,mcp,connections}.rs` | HTTP only |
| `resources/js/pages/oauth/Authorize.tsx`, `resources/js/features/settings/AppsPane.tsx` | consent, connected apps and their changes |

## Data
| Table | Fields | Constraints | Serves |
|---|---|---|---|
| connect_clients | id, client_id text, name, redirect_uris jsonb, kind, last_used_at, created_at | unique client_id; kind in registered, document; name 1 to 80 | CON-11 |
| connections | id, user_id, client_id, name, redirect_host, scope, last_used_at, ended_at, created_at | user_id cascades | CON-09, 12 |
| connect_codes | code_hash, connection data (user_id, client_id, redirect_uri, challenge, resource, scope), expires_at, used_at, connection_id | code_hash primary key | CON-08 |
| connect_tokens | id, connection_id, kind, token_hash, expires_at, used_at, created_at | unique token_hash; kind in access, refresh; cascades | CON-10, 12 |
| ai_changes (changed) | turn_id becomes nullable, connection_id added | exactly one of turn_id and connection_id set; unique (turn_id, position) stays | CON-13, 16 |
| connect_calls | connection_id, fingerprint, item_kind, item_id, created_at | primary key (connection_id, fingerprint) | CON-15 |

Later in the same milestone: `reported_schedules` (connection_id, name, when it runs in words, next_at, seen_at) and power `own_app` on run_plans and runs, with `connection_id`, `taken_at`.

## Addresses
| Method and path | Answer |
|---|---|
| POST /mcp | JSON, never SSE; 401 with `WWW-Authenticate: Bearer resource_metadata="{APP_URL}/.well-known/oauth-protected-resource/mcp", scope="planner"` without a live token; 403 on a foreign Origin; 202 for a notification; 429 over the limit |
| GET, DELETE /mcp | 405 |
| GET /.well-known/oauth-protected-resource[/mcp] | resource `{APP_URL}/mcp`, one authorization server, scope planner |
| GET /.well-known/oauth-authorization-server | issuer, the three addresses, code only, authorization_code and refresh_token, S256, auth method none, client_id_metadata_document_supported, authorization_response_iss_parameter_supported |
| POST /oauth/register | 201 client; throttled by address; public clients only; return addresses must be https, or http on localhost, 127.0.0.1 and [::1] |
| GET /oauth/authorize | sign in first if needed, then the consent page. An unknown client or return address shows an error page and never redirects; other faults go back to the app as an OAuth error with `iss` and `state` |
| POST /oauth/authorize | session and CSRF as every page; { allow }; 303 to the app |
| POST /oauth/token | form body; code or refresh; OAuth error JSON |
| GET /settings/apps | page Settings, section apps, props appSettings: { address, connections: Connection[], asked: AppChange[], changes: AppChange[], more: string \| null } |
| DELETE /settings/apps/{id} | 204 |
| POST /agent/changes/{id}/undo and /answer | as in agent.md; they work for changes of either source |

Shared prop `connections: { waiting: number } | null`.

## Decisions
- **We write the server by hand**, about seven methods. The framework has no MCP or OAuth server and cannot mount another one's service; rmcp would bring its own HTTP server beside ours. It stays the way out if we ever need streaming.
- **Both protocol eras are answered.** 2026-07-28 (`server/discover`, no session, header checks) and the older `initialize` handshake (2025-11-25 back to 2025-03-26). Claude is known to use either.
- **Tokens are random, 256 bits, stored only as SHA-256.** Access tokens live an hour, refresh tokens 90 days from last use and change on every use. A refresh token or a code used twice ends the connection, because one of the two users is a thief; a repeat within 30 seconds is taken as a lost answer and only refused.
- **A token is for our `/mcp` address only** (`resource`), and codes are bound to the client, the return address and the S256 challenge, live 60 seconds and work once.
- **Client metadata documents are fetched only from `https://claude.ai/` and `https://chatgpt.com/`**, 5 seconds, 64 KB, no redirects, kept for a day. Any other app registers. Rejected: fetching any address, which would let a stranger make our server call into a private network.
- **`src/agent/tools.rs` and the connector share actions, not wrappers.** An action takes the person and a `Source` (a turn or a connection). Rejected: invented chat turns, which would show up as chats and block the one-running-turn rule.
- **Deleting stays a question answered inside Facedive.** An app may be set to approve everything by itself, so its own approval is not the person's yes (BR-AGT-02).
- **Repeats:** the same tool with the same arguments from one connection within ten minutes returns the first item. The reply says so, so an app that truly wants two can change the title.
- **Titles come back as data.** Descriptions of tools give no orders to the model beyond what the tool does.
- Every tool carries title, readOnlyHint, destructiveHint, idempotentHint and openWorldHint: false. Edits are marked destructive because ChatGPT counts overwriting as such.
- Results stay under 100,000 characters.

Facts about both apps were read on 2026-12-27 from claude.com/docs/connectors, the MCP specification and OpenAI's public repositories. ChatGPT's own docs could not be opened from here, so its return address and registration must be proven with a real account.
- **An http return address on the person's own computer matches with any port** (RFC 8252; Claude Code needs it) and is never shown as verified, because any program there can listen.
- **Every page forbids framing**, so no other site can trick a person into pressing Allow.
- **Anything that changes a password calls `grants::end_all`.** Today that is only the reset.
- An Origin other than our own, claude.ai or chatgpt.com gets 403; no Origin is fine. Every method needs a token. 120 calls a minute for each connection, 10 registrations a minute for each network. Apps without a live connection are forgotten after 90 days.
