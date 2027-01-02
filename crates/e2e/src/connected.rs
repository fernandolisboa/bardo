//! Network accounts already connected, for journeys that are not about
//! signing in: made-up tokens that no network would take, kept where Bardo
//! keeps real ones.

use std::time::Duration;

use anyhow::anyhow;
use bardo_app::Bardo;
use bardo_domain::{
    ConnectedIdentity, ConnectionStatus, Network, NetworkConnection, NetworkConnectionRepository,
    SecretText, TokenGrant, TokenSet,
};
use bardo_storage::{DataPaths, Database};
use serde_json::{Value, json};

/// What each network gives a connection, as its adapter asks for it.
fn scopes(network: Network) -> &'static [&'static str] {
    match network {
        Network::YouTube => &[
            "https://www.googleapis.com/auth/youtube.upload",
            "https://www.googleapis.com/auth/youtube",
            "https://www.googleapis.com/auth/yt-analytics.readonly",
            "https://www.googleapis.com/auth/yt-analytics-monetary.readonly",
        ],
        Network::InstagramReels => &[
            "instagram_basic",
            "instagram_content_publish",
            "instagram_manage_insights",
            "pages_show_list",
            "pages_read_engagement",
        ],
        Network::TikTok => &["user.info.basic", "video.upload", "video.list"],
        _ => &[
            "tweet.read",
            "tweet.write",
            "users.read",
            "media.write",
            "offline.access",
        ],
    }
}

/// Who the recordings say each network's account is.
fn identity(network: Network) -> (&'static str, &'static str) {
    match network {
        Network::YouTube => ("UCx9Fixture-Channel-Id01", "Arquivos do Espaço"),
        Network::InstagramReels => ("17841405309211845", "@spacearchives"),
        Network::TikTok => ("723f24d7-e717-40f8-a2b6-cb8464cd23b4", "Arquivos do Espaço"),
        _ => ("1840000000000000001", "@arquivosdoespaco"),
    }
}

/// Connects every account of `list` (`youtube`, `instagram_reels`, `tiktok`,
/// `x` or `all`) for longer than any journey.
pub fn connect(bardo: &mut Bardo, list: &str) -> anyhow::Result<Value> {
    let db = Database::open(&DataPaths::local_default()?.database)?;
    let secrets = bardo_storage::platform_connection_secrets()?;
    let (owner, now) = (bardo.profile().id, std::time::SystemTime::now());
    let networks: Vec<Network> = match list {
        "all" => Network::sign_in_networks().collect(),
        list => (list.split(','))
            .map(|one| {
                Network::sign_in_networks()
                    .find(|network| network.code() == one)
                    .ok_or_else(|| anyhow!("no network is {one}"))
            })
            .collect::<Result<_, _>>()?,
    };
    let mut connected = Vec::new();
    for channel in bardo.channels()? {
        for account in bardo.network_accounts(channel.id)? {
            if !networks.contains(&account.network) {
                continue;
            }
            let secret = |what: &str| SecretText::new(format!("qa-{what}-{}", account.id));
            let grant = TokenGrant {
                access_token: secret("access"),
                refresh_token: Some(secret("refresh")),
                expires_in: Duration::from_secs(900 * 86_400),
                scopes: Vec::new(),
            };
            let tokens = TokenSet::granted(&grant, now);
            secrets
                .set_tokens(owner, account.id, &tokens)
                .map_err(|error| anyhow!("keeping the tokens: {error:?}"))?;
            let handle = account.details.handle();
            let identity = identity(account.network);
            NetworkConnectionRepository::save(
                &db,
                &NetworkConnection {
                    account: account.id,
                    owner,
                    status: ConnectionStatus::Connected,
                    identity: ConnectedIdentity {
                        id: identity.0.to_owned(),
                        name: identity.1.to_owned(),
                    },
                    scopes: scopes(account.network)
                        .iter()
                        .map(|scope| (*scope).to_owned())
                        .collect(),
                    expires_at: tokens.expires_at(),
                    connected_at: now,
                    refreshed_at: None,
                },
            )?;
            connected.push(format!("{} {handle}", account.network.code()));
        }
    }
    Ok(json!({ "connected": connected }))
}
