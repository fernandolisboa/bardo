//! The ChatGPT plan's sign-in (#571) against a stand-in authorization
//! server on the loopback address: it plays OpenAI's sign-in and API as
//! their pages describe them, signs ID tokens with a test key and keeps
//! every request it got. Nothing here reaches OpenAI.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime};

use bardo_ai::ChatGptPlan;
use bardo_ai::chatgpt_plan::{FIRST_SIGN_IN_CLIENT, PLAN_SCOPE, SCOPES};
use bardo_ai::http::UreqTransport;
use bardo_domain::{
    ConsentAnswer, PlanIdentity, PlanSession, PlanSignIn, SecretText, SignInContext,
    SignInFailureKind, TokenSet,
};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::{Value, json};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/chatgpt-plan");
const ISSUED: &str = "oaiapp_test0001";
const HOST: &str = "bardo-host-0001";

/// One request the stand-in got.
#[derive(Debug, Clone)]
struct Seen {
    method: String,
    path: String,
    query: String,
    authorization: Option<String>,
    body: String,
}

impl Seen {
    fn form(&self) -> Vec<(String, String)> {
        form_urlencoded::parse(self.body.as_bytes())
            .into_owned()
            .collect()
    }

    fn field(&self, name: &str) -> Option<String> {
        self.form()
            .into_iter()
            .find(|(field, _)| field == name)
            .map(|(_, value)| value)
    }
}

type Answer = Box<dyn Fn(&Seen) -> (u16, String) + Send + Sync>;

/// The stand-in server: answers each request with `answer` and keeps it.
struct StandIn {
    url: String,
    /// The nonce of the last consent address a test built, which the
    /// stand-in's ID token carries unless its script names another.
    nonce: Arc<Mutex<String>>,
    seen: Arc<Mutex<Vec<Seen>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl StandIn {
    fn start(answer: Answer) -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let (seen, stop) = (Arc::clone(&seen), Arc::clone(&stop));
            std::thread::spawn(move || {
                while !stop.load(Ordering::SeqCst) {
                    let Ok((stream, _)) = listener.accept() else {
                        std::thread::sleep(Duration::from_millis(5));
                        continue;
                    };
                    stream.set_nonblocking(false).unwrap();
                    let mut reader = BufReader::new(stream);
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    let mut parts = line.split_whitespace();
                    let method = parts.next().unwrap_or_default().to_owned();
                    let target = parts.next().unwrap_or_default().to_owned();
                    let (mut length, mut authorization) = (0, None);
                    loop {
                        let mut header = String::new();
                        reader.read_line(&mut header).unwrap();
                        let header = header.trim_end();
                        if header.is_empty() {
                            break;
                        }
                        let (name, value) = header.split_once(':').unwrap();
                        match name.to_ascii_lowercase().as_str() {
                            "content-length" => length = value.trim().parse().unwrap(),
                            "authorization" => authorization = Some(value.trim().to_owned()),
                            _ => {}
                        }
                    }
                    let mut body = vec![0; length];
                    reader.read_exact(&mut body).unwrap();
                    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
                    let request = Seen {
                        method,
                        path: path.to_owned(),
                        query: query.to_owned(),
                        authorization,
                        body: String::from_utf8(body).unwrap(),
                    };
                    let (status, text) = answer(&request);
                    seen.lock().unwrap().push(request);
                    let mut stream = reader.into_inner();
                    let _ = write!(
                        stream,
                        "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\n\
                         Content-Length: {}\r\nConnection: close\r\n\r\n{text}",
                        text.len()
                    );
                }
            })
        };
        Self {
            url,
            nonce: Arc::default(),
            seen,
            stop,
            thread: Some(thread),
        }
    }

    fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }

    fn paths(&self) -> Vec<String> {
        self.seen().into_iter().map(|seen| seen.path).collect()
    }

    fn plan(&self) -> ChatGptPlan<UreqTransport> {
        ChatGptPlan::with_endpoints(
            UreqTransport::without_proxy(Duration::from_secs(10)),
            &self.url,
            &format!("{}/v1", self.url),
        )
    }
}

impl Drop for StandIn {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

/// An ID token signed with a test key.
fn signed_with(alg: &str, key: &str, claims: &Value) -> String {
    let pkcs8 = std::fs::read(format!("{FIXTURES}/{key}-key.pk8")).unwrap();
    let pair = ring::signature::RsaKeyPair::from_pkcs8(&pkcs8).unwrap();
    let header = URL_SAFE_NO_PAD.encode(json!({"alg": alg, "kid": "test-key-1"}).to_string());
    let claims = URL_SAFE_NO_PAD.encode(claims.to_string());
    let signed = format!("{header}.{claims}");
    let mut signature = vec![0; pair.public().modulus_len()];
    pair.sign(
        &ring::signature::RSA_PKCS1_SHA256,
        &ring::rand::SystemRandom::new(),
        signed.as_bytes(),
        &mut signature,
    )
    .unwrap();
    format!("{signed}.{}", URL_SAFE_NO_PAD.encode(signature))
}

/// What the stand-in's token endpoint and ID token say; each test changes
/// what it is about.
#[derive(Clone)]
struct Script {
    issuer: Option<String>,
    audience: Value,
    azp: Option<&'static str>,
    alg: &'static str,
    nonce: Option<String>,
    expires: u64,
    subject: String,
    key: &'static str,
    scope: Option<String>,
    token_error: Option<(u16, &'static str)>,
    /// What `GET /v1/models` answers.
    models: Value,
}

impl Script {
    fn good() -> Self {
        Self {
            issuer: None,
            audience: ISSUED.into(),
            azp: None,
            alg: "RS256",
            nonce: None,
            expires: now() + 3_600,
            subject: "user-abc".into(),
            key: "signing",
            scope: Some(SCOPES.into()),
            token_error: None,
            // The shape OpenAI's *Models and inference* page documents
            // (read 2026-12-18): a `models` array whose entries carry a
            // `slug`, a `display_name` and a `visibility`.
            models: json!({"models": [
                {"slug": "gpt-6.2-sol", "display_name": "GPT-6.2 Sol", "visibility": "list"},
                {"slug": "gpt-6-internal", "display_name": "Internal", "visibility": "hide"},
                {"slug": "gpt-6-luna", "display_name": "GPT-6 Luna", "visibility": "list"},
            ]}),
        }
    }
}

/// A stand-in that plays OpenAI: the nonce of the last consent comes back
/// in the ID token unless the script names another.
fn openai(script: Script) -> StandIn {
    let jwks = std::fs::read_to_string(format!("{FIXTURES}/jwks.json")).unwrap();
    let nonce: Arc<Mutex<String>> = Arc::default();
    let url = Arc::new(Mutex::new(String::new()));
    let mut standin = {
        let (nonce, url) = (Arc::clone(&nonce), Arc::clone(&url));
        StandIn::start(Box::new(move |seen: &Seen| match seen.path.as_str() {
            "/.well-known/jwks.json" => (200, jwks.clone()),
            "/api/accounts/oauth/token" => {
                if let Some((status, code)) = script.token_error {
                    return (status, json!({"error": code}).to_string());
                }
                let refreshing = seen.field("grant_type").as_deref() == Some("refresh_token");
                let mut claims = json!({
                    "iss": script.issuer.clone().unwrap_or_else(|| url.lock().unwrap().clone()),
                    "aud": script.audience,
                    "sub": script.subject,
                    "email": "pat@example.com",
                    "exp": script.expires,
                    "nonce": script.nonce.clone().unwrap_or_else(|| nonce.lock().unwrap().clone()),
                });
                if let Some(azp) = script.azp {
                    claims["azp"] = json!(azp);
                }
                let suffix = if refreshing { "2" } else { "1" };
                (
                    200,
                    json!({
                        "access_token": format!("chatgpt-access-000{suffix}"),
                        "refresh_token": format!("chatgpt-refresh-000{suffix}"),
                        "id_token": signed_with(script.alg, script.key, &claims),
                        "token_type": "Bearer",
                        "expires_in": 3600,
                        "scope": script.scope,
                    })
                    .to_string()
                    .replace(r#","scope":null"#, ""),
                )
            }
            "/api/accounts/oauth/revoke" => (200, String::new()),
            "/v1/models" => (200, script.models.to_string()),
            "/v1/responses" => (
                200,
                [
                    r#"data: {"type":"response.created"}"#,
                    r#"data: {"type":"response.output_text.delta","delta":"ok"}"#,
                    r#"data: {"type":"response.completed"}"#,
                ]
                .join("\n\n"),
            ),
            _ => (404, "{}".into()),
        }))
    };
    *url.lock().unwrap() = standin.url.clone();
    standin.nonce = nonce;
    standin
}

fn redirect() -> &'static str {
    "http://127.0.0.1:49152/auth/callback"
}

fn context<'a>(earlier: Option<&'a PlanSession>) -> SignInContext<'a> {
    SignInContext {
        redirect_uri: redirect(),
        earlier,
        host_id: Some(HOST),
    }
}

fn query(url: &str) -> Vec<(String, String)> {
    let query = url.split_once('?').unwrap().1;
    form_urlencoded::parse(query.as_bytes())
        .into_owned()
        .collect()
}

fn param(url: &str, name: &str) -> Option<String> {
    query(url)
        .into_iter()
        .find(|(field, _)| field == name)
        .map(|(_, value)| value)
}

/// A whole first sign-in: the consent address, then the exchange of the
/// code the stand-in "browser" brought back with the issued client.
fn sign_in(
    standin: &StandIn,
    issued: Option<&str>,
    earlier: Option<&PlanSession>,
) -> Result<bardo_domain::PlanGrant, bardo_domain::SignInFailure> {
    let plan = standin.plan();
    let context = context(earlier);
    let client = plan.register(redirect(), earlier).unwrap();
    let request = plan.consent_request(&client, &context);
    let nonce = request.nonce.as_ref().unwrap().expose().to_owned();
    *standin.nonce.lock().unwrap() = nonce;
    let answer = ConsentAnswer {
        code: SecretText::new("code-0001"),
        client_id: issued.map(str::to_owned),
    };
    plan.exchange(&client, &answer, &request, &context)
}

fn session(grant: &bardo_domain::PlanGrant) -> PlanSession {
    PlanSession::new(
        &grant.client_id,
        TokenSet::granted(&grant.tokens, SystemTime::now()),
    )
    .unwrap()
    .with_sign_in(
        grant.identity.clone().unwrap(),
        grant.tokens.scopes.clone(),
        grant.id_token.clone(),
    )
    .unwrap()
}

#[test]
fn a_first_sign_in_asks_with_openais_client_and_keeps_the_issued_one() {
    let standin = openai(Script::good());
    let plan = standin.plan();
    assert_eq!(plan.redirect_path(), "/auth/callback");
    assert!(plan.needs_host_id());
    let client = plan.register(redirect(), None).unwrap();
    assert_eq!(client, FIRST_SIGN_IN_CLIENT);
    let request = plan.consent_request(&client, &context(None));
    let url = &request.consent.url;
    assert!(url.starts_with(&format!("{}/api/accounts/authorize?", standin.url)));
    assert_eq!(
        param(url, "client_id").as_deref(),
        Some(FIRST_SIGN_IN_CLIENT)
    );
    assert_eq!(param(url, "ext_agent_host_id").as_deref(), Some(HOST));
    assert_eq!(param(url, "agent_name_hint").as_deref(), Some("Bardo"));
    assert_eq!(param(url, "redirect_uri").as_deref(), Some(redirect()));
    assert_eq!(param(url, "scope").as_deref(), Some(SCOPES));
    assert_eq!(
        param(url, "resource").as_deref(),
        Some("https://api.openai.com/v1")
    );
    assert_eq!(param(url, "code_challenge_method").as_deref(), Some("S256"));
    assert_eq!(
        param(url, "nonce").as_deref(),
        Some(request.nonce.as_ref().unwrap().expose())
    );
    assert_eq!(param(url, "id_token_hint"), None);
    // Building the address sends nothing.
    assert!(standin.seen().is_empty());

    let grant = sign_in(&standin, Some(ISSUED), None).unwrap();
    assert_eq!(grant.client_id, ISSUED);
    assert_eq!(
        grant.identity,
        Some(PlanIdentity {
            subject: "user-abc".into(),
            name: "pat@example.com".into()
        })
    );
    assert!(grant.tokens.scopes.iter().any(|scope| scope == PLAN_SCOPE));
    let token = standin
        .seen()
        .into_iter()
        .find(|seen| seen.path == "/api/accounts/oauth/token")
        .unwrap();
    assert_eq!(token.method, "POST");
    assert_eq!(token.field("client_id").as_deref(), Some(ISSUED));
    assert_eq!(
        token.field("grant_type").as_deref(),
        Some("authorization_code")
    );
    assert_eq!(token.field("redirect_uri").as_deref(), Some(redirect()));
    assert!(token.field("code_verifier").is_some());
    assert_eq!(token.field("client_secret"), None);
}

#[test]
fn a_later_sign_in_uses_the_saved_client_and_refuses_another() {
    let standin = openai(Script::good());
    let first = session(&sign_in(&standin, Some(ISSUED), None).unwrap());
    let plan = standin.plan();
    let client = plan.register(redirect(), Some(&first)).unwrap();
    assert_eq!(client, ISSUED);
    let request = plan.consent_request(&client, &context(Some(&first)));
    assert_eq!(param(&request.consent.url, "agent_name_hint"), None);
    assert_eq!(
        param(&request.consent.url, "id_token_hint").as_deref(),
        first.id_token()
    );
    assert_eq!(
        param(&request.consent.url, "ext_agent_host_id").as_deref(),
        Some(HOST)
    );

    // The callback may leave the client id out; another one is refused.
    assert!(sign_in(&standin, None, Some(&first)).is_ok());
    let other = sign_in(&standin, Some("oaiapp_other"), Some(&first)).unwrap_err();
    assert_eq!(other.kind, SignInFailureKind::ClientRejected);
}

#[test]
fn a_first_sign_in_without_an_issued_client_is_refused() {
    let standin = openai(Script::good());
    assert!(sign_in(&standin, None, None).is_err());
    assert!(sign_in(&standin, Some(FIRST_SIGN_IN_CLIENT), None).is_err());
    assert!(
        !standin
            .paths()
            .contains(&"/api/accounts/oauth/token".to_owned()),
        "no code is traded without an issued client"
    );
}

#[test]
fn an_id_token_that_does_not_hold_keeps_nothing() {
    let cases: Vec<(&str, Script)> = vec![
        (
            "forged signature",
            Script {
                key: "other",
                ..Script::good()
            },
        ),
        (
            "other issuer",
            Script {
                issuer: Some("https://auth.example.com".into()),
                ..Script::good()
            },
        ),
        (
            "other audience",
            Script {
                audience: "oaiapp_other".into(),
                ..Script::good()
            },
        ),
        (
            "other nonce",
            Script {
                nonce: Some("replayed".into()),
                ..Script::good()
            },
        ),
        (
            "not RS256",
            Script {
                alg: "HS256",
                ..Script::good()
            },
        ),
        (
            "no algorithm",
            Script {
                alg: "none",
                ..Script::good()
            },
        ),
        (
            "several audiences, issued to another",
            Script {
                audience: json!([ISSUED, "oaiapp_other"]),
                azp: Some("oaiapp_other"),
                ..Script::good()
            },
        ),
        (
            "expired",
            Script {
                expires: now() - 3_600,
                ..Script::good()
            },
        ),
    ];
    for (case, script) in cases {
        let standin = openai(script);
        let failure = sign_in(&standin, Some(ISSUED), None).unwrap_err();
        assert!(failure.detail.contains("ID token"), "{case}: {failure:?}");
    }
}

#[test]
fn a_sign_in_without_the_plans_scope_is_not_kept() {
    let standin = openai(Script {
        scope: Some("openid profile email offline_access".into()),
        ..Script::good()
    });
    let failure = sign_in(&standin, Some(ISSUED), None).unwrap_err();
    assert_eq!(failure.kind, SignInFailureKind::NotAllowed);
    assert!(failure.detail.contains(PLAN_SCOPE), "{failure:?}");
}

#[test]
fn an_answer_without_scope_granted_what_was_asked() {
    let standin = openai(Script {
        scope: None,
        ..Script::good()
    });
    let grant = sign_in(&standin, Some(ISSUED), None).unwrap();
    assert!(grant.tokens.scopes.iter().any(|scope| scope == PLAN_SCOPE));
}

#[test]
fn tokens_bardo_will_not_keep_are_handed_back() {
    let standin = openai(Script {
        scope: Some("openid profile email offline_access".into()),
        ..Script::good()
    });
    sign_in(&standin, Some(ISSUED), None).unwrap_err();
    let revoked = standin
        .seen()
        .into_iter()
        .find(|seen| seen.path == "/api/accounts/oauth/revoke")
        .expect("a revocation");
    assert_eq!(
        revoked.field("token").as_deref(),
        Some("chatgpt-refresh-0001")
    );
}

#[test]
fn another_account_cannot_replace_a_kept_sign_in() {
    let standin = openai(Script::good());
    let first = session(&sign_in(&standin, Some(ISSUED), None).unwrap());
    let standin = openai(Script {
        subject: "user-someone-else".into(),
        ..Script::good()
    });
    let failure = sign_in(&standin, Some(ISSUED), Some(&first)).unwrap_err();
    assert_eq!(failure.kind, SignInFailureKind::NotAllowed);
}

#[test]
fn refusals_of_the_code_say_why() {
    for (status, code, kind) in [
        (400, "invalid_grant", SignInFailureKind::Refused),
        (401, "invalid_client", SignInFailureKind::ClientRejected),
        (
            503,
            "temporarily_unavailable",
            SignInFailureKind::NetworkDown,
        ),
    ] {
        let standin = openai(Script {
            token_error: Some((status, code)),
            ..Script::good()
        });
        assert_eq!(
            sign_in(&standin, Some(ISSUED), None).unwrap_err().kind,
            kind,
            "{code}"
        );
    }
}

#[test]
fn a_refresh_keeps_the_grant_and_a_spent_token_is_refused_for_good() {
    let standin = openai(Script::good());
    let grant = standin
        .plan()
        .refresh(ISSUED, "chatgpt-refresh-0001")
        .unwrap();
    assert_eq!(grant.access_token.expose(), "chatgpt-access-0002");
    assert_eq!(
        grant.refresh_token.as_ref().map(SecretText::expose),
        Some("chatgpt-refresh-0002")
    );
    let refresh = standin.seen().pop().unwrap();
    assert_eq!(
        refresh.field("grant_type").as_deref(),
        Some("refresh_token")
    );
    assert_eq!(refresh.field("client_id").as_deref(), Some(ISSUED));
    assert_eq!(refresh.field("scope"), None, "the refresh keeps the grant");

    for code in [
        "invalid_grant",
        "refresh_token_reused",
        "refresh_token_expired",
    ] {
        let standin = openai(Script {
            token_error: Some((400, code)),
            ..Script::good()
        });
        let failure = standin.plan().refresh(ISSUED, "r").unwrap_err();
        assert_eq!(failure.kind, SignInFailureKind::Refused, "{code}");
    }
}

#[test]
fn bardos_own_check_reads_the_models_and_sends_no_request_to_a_model() {
    let standin = openai(Script::good());
    let account = standin.plan().account("chatgpt-access-0001").unwrap();
    assert_eq!(account.models, ["gpt-6.2-sol", "gpt-6-luna"]);
    assert_eq!(account.credits, None);
    let seen = standin.seen();
    assert_eq!(seen.len(), 1);
    assert_eq!(
        (seen[0].method.as_str(), seen[0].path.as_str()),
        ("GET", "/v1/models")
    );
    assert_eq!(
        seen[0].authorization.as_deref(),
        Some("Bearer chatgpt-access-0001")
    );
}

#[test]
fn the_model_list_keeps_the_listed_slugs_in_the_servers_order() {
    // Only entries meant for display are kept, and their `slug` is what a
    // request sends as `model`.
    let standin = openai(Script::good());
    let account = standin.plan().account("chatgpt-access-0001").unwrap();
    assert_eq!(account.models, ["gpt-6.2-sol", "gpt-6-luna"]);
}

#[test]
fn the_api_keys_model_list_shape_is_read_too() {
    // The plain API's `data` of `id`s, in case the plan's answer is that.
    let standin = openai(Script {
        models: json!({"object": "list", "data": [{"id": "gpt-6.2-sol"}, {"id": "gpt-6-luna"}]}),
        ..Script::good()
    });
    let account = standin.plan().account("chatgpt-access-0001").unwrap();
    assert_eq!(account.models, ["gpt-6.2-sol", "gpt-6-luna"]);
}

#[test]
fn a_model_list_with_neither_shape_is_unexpected() {
    let standin = openai(Script {
        models: json!({"object": "list"}),
        ..Script::good()
    });
    let failure = standin.plan().account("chatgpt-access-0001").unwrap_err();
    assert_eq!(failure.kind, SignInFailureKind::Unexpected);
}

#[test]
fn the_users_check_sends_one_tiny_request_with_the_plans_rules() {
    let standin = openai(Script::good());
    standin.plan().prove("chatgpt-access-0001").unwrap();
    let seen = standin.seen();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].path, "/v1/responses");
    let body: Value = serde_json::from_str(&seen[0].body).unwrap();
    assert_eq!(body["store"], false);
    assert_eq!(body["stream"], true);
    assert_eq!(body["model"], "gpt-6-luna");
    for refused in [
        "max_output_tokens",
        "background",
        "temperature",
        "metadata",
        "user",
    ] {
        assert!(body.get(refused).is_none(), "{refused}");
    }
}

#[test]
fn plan_refusals_reach_the_check() {
    let cases = [
        (
            401,
            r#"{"error":{"code":"subscription_sharing_invalid_user","message":"m"}}"#,
            SignInFailureKind::Refused,
        ),
        (
            403,
            r#"{"error":{"code":"subscription_sharing_user_not_eligible","message":"m"}}"#,
            SignInFailureKind::NotAllowed,
        ),
        (
            429,
            r#"{"error":{"code":"subscription_sharing_usage_limit_exceeded","message":"m"}}"#,
            SignInFailureKind::LimitReached,
        ),
        (
            503,
            r#"{"detail":"direct routing unavailable"}"#,
            SignInFailureKind::NetworkDown,
        ),
        (403, r#"{"detail":"region"}"#, SignInFailureKind::NotAllowed),
    ];
    for (status, body, kind) in cases {
        let standin = StandIn::start(Box::new(move |_: &Seen| (status, body.to_owned())));
        let plan = standin.plan();
        assert_eq!(plan.account("t").unwrap_err().kind, kind, "{body}");
        assert_eq!(plan.prove("t").unwrap_err().kind, kind, "{body}");
    }
    // A limit that arrives in the stream fails the check too.
    let standin = StandIn::start(Box::new(|_: &Seen| {
        (
            200,
            r#"data: {"type":"response.failed","response":{"error":{"code":"subscription_sharing_usage_limit_exceeded","message":"m"}}}"#
                .to_owned(),
        )
    }));
    assert_eq!(
        standin.plan().prove("t").unwrap_err().kind,
        SignInFailureKind::LimitReached
    );
}

#[test]
fn disconnecting_revokes_the_refresh_token() {
    let standin = openai(Script::good());
    standin
        .plan()
        .revoke(ISSUED, "chatgpt-refresh-0001")
        .unwrap();
    let revoke = standin.seen().pop().unwrap();
    assert_eq!(revoke.path, "/api/accounts/oauth/revoke");
    assert_eq!(
        revoke.field("token").as_deref(),
        Some("chatgpt-refresh-0001")
    );
    assert_eq!(
        revoke.field("token_type_hint").as_deref(),
        Some("refresh_token")
    );
    assert_eq!(revoke.field("client_id").as_deref(), Some(ISSUED));
    assert!(
        revoke.query.is_empty(),
        "the token never goes in an address"
    );
}

#[test]
fn a_sign_in_survives_the_secret_store_form() {
    let standin = openai(Script::good());
    let kept = session(&sign_in(&standin, Some(ISSUED), None).unwrap());
    let read = PlanSession::decode(&kept.encode().unwrap()).unwrap();
    assert_eq!(read, kept);
    assert!(read.scopes().iter().any(|scope| scope == PLAN_SCOPE));
}
