//! What a journey starts from and no one can do in Bardo's window on a
//! runner: an account signed in to its network, and rows as an older Bardo,
//! or a day long past, left them.

use std::path::Path;
use std::time::{Duration, SystemTime};

use anyhow::{anyhow, bail};
use bardo_app::Bardo;
use bardo_domain::{
    ConnectedIdentity, ConnectionStatus, Network, NetworkAccountRepository, NetworkConnection,
    NetworkConnectionRepository, Provider, SecretText, TokenGrant, TokenSet,
};
use bardo_storage::Database;
use rusqlite::Connection;
use serde_json::{Value, json};

/// Runs `sql` on the database, which has to change something: a start that
/// is not what its journey says would prove the wrong thing.
pub fn change(database: &Path, sql: &str) -> anyhow::Result<Value> {
    let connection = Connection::open(database)?;
    connection.execute_batch("PRAGMA foreign_keys = ON")?;
    connection.execute_batch(sql)?;
    let rows = connection.total_changes();
    if rows == 0 {
        bail!("nothing changed: {sql}");
    }
    Ok(json!({ "rows": rows }))
}

/// Takes away the keys `save-keys` saved for `providers`.
pub fn remove_keys(bardo: &mut Bardo, providers: &[String]) -> anyhow::Result<Value> {
    for code in providers {
        let provider: Provider = code.parse()?;
        bardo
            .remove_provider_key(provider)
            .map_err(|error| anyhow!("removing the {code} key: {error:?}"))?;
    }
    Ok(json!({ "removed": providers }))
}

/// Signs every account on `networks` in, with made-up tokens that do not run
/// out during a run.
pub fn connect(bardo: &Bardo, database: &Path, networks: &[String]) -> anyhow::Result<Value> {
    let db = Database::open(database)?;
    let secrets = bardo_storage::platform_connection_secrets()?;
    let owner = bardo.profile().id;
    let now = SystemTime::now();
    let mut connected = Vec::new();
    for code in networks {
        let network: Network = code.parse()?;
        let (identity, scopes) = granted(network)?;
        let scopes: Vec<String> = scopes.iter().map(|&one| one.to_owned()).collect();
        let tokens = TokenSet::granted(
            &TokenGrant {
                access_token: SecretText::new("e2e-account-access"),
                refresh_token: Some(SecretText::new("e2e-account-refresh")),
                expires_in: Duration::from_secs(30 * 24 * 3600),
                scopes: scopes.clone(),
            },
            now,
        );
        for channel in bardo.channels()? {
            for account in NetworkAccountRepository::list(&db, channel.id)? {
                if account.network != network {
                    continue;
                }
                secrets
                    .set_tokens(owner, account.id, &tokens)
                    .map_err(|error| anyhow!("the tokens of {code}: {error:?}"))?;
                let name = account.details.handle().to_owned();
                NetworkConnectionRepository::save(
                    &db,
                    &NetworkConnection {
                        account: account.id,
                        owner,
                        status: ConnectionStatus::Connected,
                        identity: ConnectedIdentity {
                            id: identity.to_owned(),
                            name: name.clone(),
                        },
                        scopes: scopes.clone(),
                        expires_at: tokens.expires_at(),
                        connected_at: now,
                        refreshed_at: None,
                    },
                )?;
                connected.push(format!("{code}: {name}"));
            }
        }
    }
    if connected.is_empty() {
        bail!("no account on {networks:?}");
    }
    Ok(json!({ "connected": connected }))
}

/// Who a connection acts as, and what it may do: the adapters' own scopes.
fn granted(network: Network) -> anyhow::Result<(&'static str, &'static [&'static str])> {
    Ok(match network {
        Network::YouTube => (
            "UCe2eArchives",
            &[
                "https://www.googleapis.com/auth/youtube.upload",
                "https://www.googleapis.com/auth/youtube",
                "https://www.googleapis.com/auth/yt-analytics.readonly",
                "https://www.googleapis.com/auth/yt-analytics-monetary.readonly",
            ],
        ),
        Network::InstagramReels => (
            "17841400000000001",
            &[
                "instagram_basic",
                "instagram_content_publish",
                "instagram_manage_insights",
                "pages_show_list",
                "pages_read_engagement",
            ],
        ),
        Network::TikTok => (
            "e2e-open-id",
            &["user.info.basic", "video.upload", "video.list"],
        ),
        other => bail!("no journey connects {other:?}"),
    })
}
