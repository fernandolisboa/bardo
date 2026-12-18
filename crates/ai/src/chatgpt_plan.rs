//! The ChatGPT plan's sign-in (#571, ADR-0061 decision 4,
//! `docs/spec/openai-and-google.md`): OpenAI's *Sign in with ChatGPT* with
//! ChatGPT plan usage, the flow OpenAI's pages give an open-source app that
//! runs on the user's own computer.
//!
//! OpenID Connect with PKCE on the loopback address. The first sign-in goes
//! out with OpenAI's `dynamic_agent_client`, this computer's host id and
//! Bardo's name; the callback brings back the client id OpenAI issued for
//! the account, which every later sign-in, refresh and revocation uses. The
//! ID token is verified (signature against OpenAI's published keys, issuer,
//! audience, expiry, nonce) and the plan's scope looked for before anything
//! is kept. Bardo's own check reads the account's models and uses none of
//! the plan; the user's **Check** also sends one tiny request, since only a
//! finished answer proves the plan can be used.
//!
//! The route is behind `bardo_app`'s `CHATGPT_PLAN_ROUTE_ON` (on since
//! #590): nothing constructs this adapter in a build that turns it off, and
//! its tests run against a stand-in authorization server on the loopback
//! address.

use std::time::{Duration, SystemTime};

use bardo_domain::{
    ConsentAnswer, ConsentRequest, PlanAccount, PlanConsentRequest, PlanGrant, PlanIdentity,
    PlanSession, PlanSignIn, Provider, SecretText, SignInContext, SignInFailure, SignInFailureKind,
    TokenGrant,
};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::higgsfield_plan::{parse_grant, random_text};
use crate::http::{HttpRequest, HttpResponse, Transport, UreqTransport};

/// OpenAI's sign-in, as its OpenID configuration names it (read on
/// 2026-12-14). Also the ID token's issuer.
pub const AUTH_URL: &str = "https://auth.openai.com";
/// The API the plan's requests go to; also the `resource` the tokens are for.
pub const API_URL: &str = "https://api.openai.com/v1";

/// The client a first sign-in goes out with; OpenAI issues the account's
/// own client id in its answer.
pub const FIRST_SIGN_IN_CLIENT: &str = "dynamic_agent_client";
/// The scopes asked for: the identity, a refresh token, and plan usage.
pub const SCOPES: &str =
    "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";
/// Without it the sign-in is an identity only: the plan cannot be used.
pub const PLAN_SCOPE: &str = "chatgpt.tokens.use.direct";
/// The scopes the plan needs, checked at sign-in and at every check.
const REQUIRED_SCOPES: [&str; 2] = ["resource.invoke", PLAN_SCOPE];
/// The name OpenAI shows the user for the app.
const APP_NAME: &str = "Bardo";
/// The fixed callback path: only the port may change between sign-ins.
const CALLBACK_PATH: &str = "/auth/callback";
/// The model of the user's tiny check request: the quick one.
const CHECK_MODEL: &str = crate::openai::QUICK_MODEL;
/// How far apart Bardo's clock and OpenAI's may be when the ID token's
/// expiry is read.
const CLOCK_LEEWAY: Duration = Duration::from_secs(120);

/// Refresh refusals that mean the refresh token cannot be used again: the
/// tokens are forgotten and the user signs in again.
const SPENT_REFRESH: [&str; 6] = [
    "invalid_grant",
    "invalid_refresh_token",
    "token_expired",
    "refresh_token_expired",
    "refresh_token_invalidated",
    "refresh_token_reused",
];

pub struct ChatGptPlan<T: Transport = UreqTransport> {
    transport: T,
    auth_url: String,
    api_url: String,
}

impl ChatGptPlan {
    pub fn new() -> Self {
        Self::with_endpoints(
            UreqTransport::new(Duration::from_secs(30)),
            AUTH_URL,
            API_URL,
        )
    }
}

impl Default for ChatGptPlan {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Transport> ChatGptPlan<T> {
    /// What must hold before a sign-in's tokens are kept: the plan's
    /// scopes, a verified ID token, and the same account as before.
    fn checked(
        &self,
        issued: &str,
        tokens: TokenGrant,
        body: &Value,
        request: &PlanConsentRequest,
        context: &SignInContext<'_>,
    ) -> Result<PlanGrant, SignInFailure> {
        let missing: Vec<&str> = REQUIRED_SCOPES
            .into_iter()
            .filter(|scope| !tokens.scopes.iter().any(|granted| granted == scope))
            .collect();
        if !missing.is_empty() {
            return Err(SignInFailure::new(
                SignInFailureKind::NotAllowed,
                format!(
                    "the sign-in did not grant the plan's use ({} missing)",
                    missing.join(", ")
                ),
            ));
        }
        let id_token = body["id_token"]
            .as_str()
            .filter(|token| !token.is_empty() && token.chars().all(|c| c.is_ascii_graphic()))
            .ok_or_else(|| unexpected("the token answer has no ID token"))?;
        let nonce = request
            .nonce
            .as_ref()
            .ok_or_else(|| unexpected("the sign-in was started without a nonce"))?;
        let identity = self.verify(id_token, issued, nonce)?;
        if let Some(earlier) = context.earlier.and_then(PlanSession::identity)
            && earlier.subject != identity.subject
        {
            return Err(SignInFailure::new(
                SignInFailureKind::NotAllowed,
                "another ChatGPT account signed in: sign out of the plan first",
            ));
        }
        Ok(PlanGrant {
            tokens,
            client_id: issued.to_owned(),
            identity: Some(identity),
            id_token: Some(SecretText::new(id_token)),
        })
    }

    /// The adapter against other addresses: the tests' stand-in server.
    /// `auth_url` is also the issuer the ID token must name.
    pub fn with_endpoints(transport: T, auth_url: &str, api_url: &str) -> Self {
        Self {
            transport,
            auth_url: auth_url.trim_end_matches('/').to_owned(),
            api_url: api_url.trim_end_matches('/').to_owned(),
        }
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }

    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, SignInFailure> {
        self.transport
            .send(request)
            .map_err(|error| SignInFailure::new(SignInFailureKind::Unreachable, error.0))
    }

    fn token_request(&self, fields: &[(&str, &str)]) -> Result<(TokenGrant, Value), SignInFailure> {
        let response = self.send(&HttpRequest::post_form(
            format!("{}/api/accounts/oauth/token", self.auth_url),
            fields,
        ))?;
        if !(200..=299).contains(&response.status) {
            return Err(token_failure(&response));
        }
        let grant = parse_grant(&response.body)?;
        let body = serde_json::from_str(&response.body).unwrap_or_default();
        Ok((grant, body))
    }

    /// OpenAI's published signing keys.
    fn keys(&self) -> Result<Value, SignInFailure> {
        let response = self.send(&HttpRequest::get(format!(
            "{}/.well-known/jwks.json",
            self.auth_url
        )))?;
        if !(200..=299).contains(&response.status) {
            return Err(token_failure(&response));
        }
        serde_json::from_str(&response.body)
            .map_err(|error| unexpected(format!("unreadable signing keys: {error}")))
    }

    /// The ID token's identity, once its signature, issuer, audience,
    /// expiry and nonce are what this sign-in expects.
    fn verify(
        &self,
        id_token: &str,
        client_id: &str,
        nonce: &SecretText,
    ) -> Result<PlanIdentity, SignInFailure> {
        let refused = |detail: &str| {
            SignInFailure::new(
                SignInFailureKind::Unexpected,
                format!("the ID token is not valid: {detail}"),
            )
        };
        let mut parts = id_token.split('.');
        let (Some(header), Some(claims), Some(signature), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(refused("not three parts"));
        };
        let decode = |part: &str| URL_SAFE_NO_PAD.decode(part).ok();
        let header: Value = decode(header)
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .ok_or_else(|| refused("unreadable header"))?;
        if header["alg"].as_str() != Some("RS256") {
            return Err(refused("not signed with RS256"));
        }
        let signature = decode(signature).ok_or_else(|| refused("unreadable signature"))?;
        let signed = &id_token[..header_and_claims_len(id_token)];
        let keys = self.keys()?;
        let kid = header["kid"].as_str();
        let verified = keys["keys"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|key| key["kty"].as_str() == Some("RSA"))
            .filter(|key| kid.is_none() || key["kid"].as_str() == kid)
            .any(|key| {
                let (Some(n), Some(e)) = (
                    key["n"].as_str().and_then(decode),
                    key["e"].as_str().and_then(decode),
                ) else {
                    return false;
                };
                ring::signature::RsaPublicKeyComponents { n, e }
                    .verify(
                        &ring::signature::RSA_PKCS1_2048_8192_SHA256,
                        signed.as_bytes(),
                        &signature,
                    )
                    .is_ok()
            });
        if !verified {
            return Err(refused("the signature does not match OpenAI's keys"));
        }
        let claims: Value = decode(claims)
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .ok_or_else(|| refused("unreadable claims"))?;
        if claims["iss"].as_str() != Some(self.auth_url.as_str()) {
            return Err(refused("another issuer"));
        }
        let audience = match &claims["aud"] {
            Value::String(one) => one == client_id,
            // Several audiences: the token must name this client as the
            // party it was issued to (OpenID Connect Core 3.1.3.7).
            Value::Array(many) => {
                many.iter().any(|aud| aud.as_str() == Some(client_id))
                    && (many.len() == 1 || claims["azp"].as_str() == Some(client_id))
            }
            _ => false,
        };
        if !audience {
            return Err(refused("issued to another client"));
        }
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default();
        let expires = claims["exp"].as_u64().ok_or_else(|| refused("no expiry"))?;
        if Duration::from_secs(expires).saturating_add(CLOCK_LEEWAY) <= now {
            return Err(refused("expired"));
        }
        let carried = claims["nonce"].as_str().unwrap_or_default();
        if !same_secret(carried, nonce.expose()) {
            return Err(refused("another sign-in's nonce"));
        }
        let subject = claims["sub"]
            .as_str()
            .filter(|sub| !sub.is_empty() && sub.len() <= 255 && !sub.chars().any(char::is_control))
            .ok_or_else(|| refused("no subject"))?;
        let name = claims["email"]
            .as_str()
            .or_else(|| claims["name"].as_str())
            .unwrap_or_default()
            .chars()
            .filter(|c| !c.is_control())
            // At most 320 bytes, what a kept session's line holds.
            .take(80)
            .collect();
        Ok(PlanIdentity {
            subject: subject.to_owned(),
            name,
        })
    }

    fn bearer(&self, request: HttpRequest, access_token: &str) -> HttpRequest {
        request.header("Authorization", format!("Bearer {access_token}"))
    }
}

/// Compares secrets in time that does not depend on where they differ.
fn same_secret(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |diff, (x, y)| diff | (x ^ y))
            == 0
}

/// The length of `header.claims`, the part the signature covers.
fn header_and_claims_len(token: &str) -> usize {
    token.rfind('.').unwrap_or(0)
}

fn unexpected(detail: impl Into<String>) -> SignInFailure {
    SignInFailure::new(SignInFailureKind::Unexpected, detail)
}

/// What a refusal of OpenAI's token or revocation endpoint means.
fn token_failure(response: &HttpResponse) -> SignInFailure {
    let body: Value = serde_json::from_str(&response.body).unwrap_or_default();
    let code = body["error"]
        .as_str()
        .or_else(|| body["error"]["code"].as_str())
        .unwrap_or_default();
    let detail: String = body["error_description"]
        .as_str()
        .or_else(|| body["error"]["message"].as_str())
        .unwrap_or(code)
        .chars()
        .take(300)
        .collect();
    let kind = match (response.status, code) {
        (_, code) if SPENT_REFRESH.contains(&code) => SignInFailureKind::Refused,
        (_, "invalid_client" | "unauthorized_client") => SignInFailureKind::ClientRejected,
        (429, _) => SignInFailureKind::LimitReached,
        (500..=599, _) => SignInFailureKind::NetworkDown,
        (401, _) => SignInFailureKind::ClientRejected,
        (403, _) => SignInFailureKind::NotAllowed,
        _ => SignInFailureKind::Unexpected,
    };
    SignInFailure::new(kind, format!("HTTP {}: {detail}", response.status))
}

/// What a refusal of the API means for the plan (the *Errors and recovery*
/// page): a refused token is renewed once by the caller; the plan not
/// usable by this account, or a region OpenAI does not serve, is not
/// allowed; a usage limit, or the plan unavailable, may pass.
fn api_failure(status: u16, body: &str) -> SignInFailure {
    let body: Value = serde_json::from_str(body).unwrap_or_default();
    let error = if body["error"].is_object() {
        &body["error"]
    } else {
        &body["response"]["error"]
    };
    let code = error["code"].as_str().unwrap_or_default();
    let detail: String = error["message"]
        .as_str()
        .or_else(|| body["detail"].as_str())
        .unwrap_or(code)
        .chars()
        .take(300)
        .collect();
    let kind = match (status, code) {
        (_, "subscription_sharing_invalid_user") | (401, _) => SignInFailureKind::Refused,
        (_, "subscription_sharing_user_not_eligible") | (403, _) => SignInFailureKind::NotAllowed,
        (_, "subscription_sharing_usage_limit_exceeded") | (429, _) => {
            SignInFailureKind::LimitReached
        }
        (_, "subscription_sharing_usage_unavailable" | "subscription_sharing_user_unavailable")
        | (500..=599, _) => SignInFailureKind::NetworkDown,
        _ => SignInFailureKind::Unexpected,
    };
    let code = if code.is_empty() { "-" } else { code };
    SignInFailure::new(kind, format!("HTTP {status} {code}: {detail}"))
}

impl<T: Transport> PlanSignIn for ChatGptPlan<T> {
    fn provider(&self) -> Provider {
        Provider::ChatGptPlan
    }

    fn redirect_path(&self) -> &'static str {
        CALLBACK_PATH
    }

    fn needs_host_id(&self) -> bool {
        true
    }

    fn reads_at_start(&self) -> bool {
        true
    }

    fn required_scopes(&self) -> &'static [&'static str] {
        &REQUIRED_SCOPES
    }

    /// No registration call: the first sign-in goes out with OpenAI's own
    /// client, a later one with the client id OpenAI issued then.
    fn register(
        &self,
        _redirect_uri: &str,
        earlier: Option<&PlanSession>,
    ) -> Result<String, SignInFailure> {
        Ok(earlier
            .map_or(FIRST_SIGN_IN_CLIENT, PlanSession::client_id)
            .to_owned())
    }

    fn consent_request(&self, client_id: &str, context: &SignInContext<'_>) -> PlanConsentRequest {
        // 48 random bytes make a 64-character verifier (RFC 7636).
        let verifier = random_text::<48>();
        let state = random_text::<32>();
        let nonce = random_text::<32>();
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.expose().as_bytes()));
        let mut query = form_urlencoded::Serializer::new(String::new());
        query
            .append_pair("response_type", "code")
            .append_pair("client_id", client_id)
            .append_pair("redirect_uri", context.redirect_uri)
            .append_pair("scope", SCOPES)
            .append_pair("resource", API_URL)
            .append_pair("state", state.expose())
            .append_pair("nonce", nonce.expose())
            .append_pair("code_challenge", &challenge)
            .append_pair("code_challenge_method", "S256");
        if let Some(host) = context.host_id {
            query.append_pair("ext_agent_host_id", host);
        }
        if client_id == FIRST_SIGN_IN_CLIENT {
            query.append_pair("agent_name_hint", APP_NAME);
        }
        if let Some(id_token) = context.earlier.and_then(PlanSession::id_token) {
            query.append_pair("id_token_hint", id_token);
        }
        PlanConsentRequest {
            consent: ConsentRequest {
                url: format!(
                    "{}/api/accounts/authorize?{}",
                    self.auth_url,
                    query.finish()
                ),
                state,
                verifier,
            },
            nonce: Some(nonce),
        }
    }

    fn exchange(
        &self,
        client_id: &str,
        answer: &ConsentAnswer,
        request: &PlanConsentRequest,
        context: &SignInContext<'_>,
    ) -> Result<PlanGrant, SignInFailure> {
        // The account's own client: issued with this code at a first
        // sign-in, the saved one at a later sign-in, which refuses an
        // answer for any other.
        let issued = match (
            client_id == FIRST_SIGN_IN_CLIENT,
            answer.client_id.as_deref(),
        ) {
            (true, Some(issued)) if issued != FIRST_SIGN_IN_CLIENT => issued,
            (true, _) => return Err(unexpected("the sign-in did not issue a client id")),
            (false, Some(issued)) if issued != client_id => {
                return Err(SignInFailure::new(
                    SignInFailureKind::ClientRejected,
                    "the sign-in came back for another client",
                ));
            }
            (false, _) => client_id,
        };
        let (mut tokens, body) = self.token_request(&[
            ("grant_type", "authorization_code"),
            ("client_id", issued),
            ("code", answer.code.expose()),
            ("code_verifier", request.consent.verifier.expose()),
            ("redirect_uri", context.redirect_uri),
            ("resource", API_URL),
        ])?;
        // OAuth lets an answer leave `scope` out when it is what was asked.
        if body.get("scope").is_none_or(Value::is_null) {
            tokens.scopes = SCOPES.split(' ').map(str::to_owned).collect();
        }
        match self.checked(issued, tokens.clone(), &body, request, context) {
            Ok(grant) => Ok(grant),
            Err(failure) => {
                // Tokens Bardo will not keep are handed back, best effort.
                if let Some(refresh) = &tokens.refresh_token {
                    let _ = self.revoke(issued, refresh.expose());
                }
                Err(failure)
            }
        }
    }

    fn refresh(&self, client_id: &str, refresh_token: &str) -> Result<TokenGrant, SignInFailure> {
        // No `scope`: the refresh keeps what the sign-in granted.
        self.token_request(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("client_id", client_id),
            ("resource", API_URL),
        ])
        .map(|(grant, _)| grant)
    }

    /// The models the account may use: a read that writes nothing and
    /// uses none of the plan.
    fn account(&self, access_token: &str) -> Result<PlanAccount, SignInFailure> {
        let response = self.send(&self.bearer(
            HttpRequest::get(format!("{}/models", self.api_url)),
            access_token,
        ))?;
        if !(200..=299).contains(&response.status) {
            return Err(api_failure(response.status, &response.body));
        }
        let body: Value = serde_json::from_str(&response.body)
            .map_err(|error| unexpected(format!("unreadable model list: {error}")))?;
        // OpenAI's *Models and inference* page: a `models` array whose
        // entries meant for display have `visibility: "list"`, and whose
        // `slug` is sent as `model`. The plain API's `data` of `id`s is
        // read too.
        let (entries, name) = match (body["models"].as_array(), body["data"].as_array()) {
            (Some(models), _) => (models, "slug"),
            (None, Some(data)) => (data, "id"),
            (None, None) => return Err(unexpected("the model list has no models")),
        };
        let models = entries
            .iter()
            .filter(|model| {
                model["visibility"]
                    .as_str()
                    .is_none_or(|seen| seen == "list")
            })
            .filter_map(|model| model[name].as_str())
            .filter(|id| {
                !id.is_empty() && id.len() <= 128 && id.chars().all(|c| c.is_ascii_graphic())
            })
            .map(str::to_owned)
            .collect();
        Ok(PlanAccount {
            models,
            ..PlanAccount::default()
        })
    }

    /// One tiny request on the plan, read to its end: a one-word answer
    /// from the quick model, with the plan's rules (`store: false`,
    /// `stream: true`, none of the fields the plan refuses).
    fn prove(&self, access_token: &str) -> Result<(), SignInFailure> {
        let body = json!({
            "model": CHECK_MODEL,
            "instructions": "Answer with one word.",
            "input": "Say ok.",
            "store": false,
            "stream": true,
        });
        let response = self.send(
            &self
                .bearer(
                    HttpRequest::post_json(format!("{}/responses", self.api_url), body.to_string()),
                    access_token,
                )
                .header("Accept", "text/event-stream"),
        )?;
        if !(200..=299).contains(&response.status) {
            return Err(api_failure(response.status, &response.body));
        }
        let mut completed = false;
        for data in response
            .body
            .lines()
            .filter_map(|line| line.strip_prefix("data:"))
            .map(str::trim)
        {
            let Ok(event) = serde_json::from_str::<Value>(data) else {
                continue;
            };
            match event["type"].as_str() {
                Some("response.completed") => completed = true,
                Some("response.failed" | "error") => {
                    return Err(api_failure(response.status, data));
                }
                _ => {}
            }
        }
        if completed {
            Ok(())
        } else {
            Err(unexpected("the check's answer did not finish"))
        }
    }

    /// Revokes the refresh token at OpenAI. An empty 200 is success, even
    /// for a token already invalid.
    fn revoke(&self, client_id: &str, refresh_token: &str) -> Result<(), SignInFailure> {
        let response = self.send(&HttpRequest::post_form(
            format!("{}/api/accounts/oauth/revoke", self.auth_url),
            &[
                ("token", refresh_token),
                ("token_type_hint", "refresh_token"),
                ("client_id", client_id),
            ],
        ))?;
        if (200..=299).contains(&response.status) {
            Ok(())
        } else {
            Err(token_failure(&response))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_refusals_follow_the_errors_page() {
        let kind = |status, code: &str| {
            api_failure(
                status,
                &json!({"error": {"code": code, "message": "m"}}).to_string(),
            )
            .kind
        };
        assert_eq!(
            kind(401, "subscription_sharing_invalid_user"),
            SignInFailureKind::Refused
        );
        assert_eq!(
            kind(403, "subscription_sharing_user_not_eligible"),
            SignInFailureKind::NotAllowed
        );
        assert_eq!(
            kind(429, "subscription_sharing_usage_limit_exceeded"),
            SignInFailureKind::LimitReached
        );
        assert_eq!(
            kind(503, "subscription_sharing_usage_unavailable"),
            SignInFailureKind::NetworkDown
        );
        assert_eq!(
            kind(503, "subscription_sharing_user_unavailable"),
            SignInFailureKind::NetworkDown
        );
        assert_eq!(
            kind(400, "subscription_sharing_unsupported_capability"),
            SignInFailureKind::Unexpected
        );
        // Bare refusals before the stream.
        assert_eq!(
            api_failure(401, r#"{"detail":"no"}"#).kind,
            SignInFailureKind::Refused
        );
        assert_eq!(
            api_failure(403, r#"{"detail":"region"}"#).kind,
            SignInFailureKind::NotAllowed
        );
        assert_eq!(api_failure(503, "").kind, SignInFailureKind::NetworkDown);
    }

    #[test]
    fn a_spent_refresh_token_is_refused_for_good() {
        for code in SPENT_REFRESH {
            let response = HttpResponse::new(400, json!({"error": code}).to_string());
            assert_eq!(
                token_failure(&response).kind,
                SignInFailureKind::Refused,
                "{code}"
            );
        }
        let response = HttpResponse::new(401, json!({"error": "invalid_client"}).to_string());
        assert_eq!(
            token_failure(&response).kind,
            SignInFailureKind::ClientRejected
        );
        let response = HttpResponse::new(502, "");
        assert_eq!(
            token_failure(&response).kind,
            SignInFailureKind::NetworkDown
        );
    }
}
