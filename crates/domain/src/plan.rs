//! Providers Bardo signs in to instead of saving a key (ADR-0028): the
//! Higgsfield plan, whose credits are spent through Higgsfield's MCP
//! server. Signing in is OAuth 2.1 the way MCP asks for it: the app
//! registers itself as a client (dynamic client registration), the user
//! consents in the browser, and the code comes back to the loopback
//! listener networks use. The client id and the tokens are kept together
//! in the secret store; the client id is needed again for every refresh.

use std::fmt;

use zeroize::Zeroizing;

use crate::{
    ConsentAnswer, ConsentRequest, Provider, SecretText, SignInFailure, TokenGrant, TokenSet,
};

/// A plan's credits, in hundredths: Higgsfield prices some generations in
/// half credits (17.5), never finer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Credits(u64);

impl Credits {
    pub const ZERO: Credits = Credits(0);

    pub const fn from_hundredths(hundredths: u64) -> Self {
        Credits(hundredths)
    }

    /// The credits a provider wrote as a JSON number. Negative, missing
    /// or not finite is `None`; finer than hundredths is rounded up, so an
    /// estimate never comes out low.
    pub fn from_number(value: f64) -> Option<Self> {
        (value.is_finite() && (0.0..1e15).contains(&value))
            .then(|| Credits((value * 100.0 - 1e-6).ceil().max(0.0) as u64))
    }

    pub fn hundredths(self) -> u64 {
        self.0
    }
}

impl fmt::Display for Credits {
    /// Whole credits without decimals, others with as few as they need:
    /// `10`, `17.5`, `0.25`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (whole, cents) = (self.0 / 100, self.0 % 100);
        match cents {
            0 => write!(f, "{whole}"),
            cents if cents % 10 == 0 => write!(f, "{whole}.{}", cents / 10),
            cents => write!(f, "{whole}.{cents:02}"),
        }
    }
}

/// The account a plan's tokens act as, as its provider describes it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PlanAccount {
    /// The plan's name as the provider gives it (`free`, `plus`, `ultra`);
    /// empty when the provider does not say.
    pub plan: String,
    /// The credits left to spend, for a plan that counts in credits (the
    /// Higgsfield plan). The ChatGPT plan has none to read.
    pub credits: Option<Credits>,
    /// Who signed in, as the sign-in named them (the ChatGPT plan's ID
    /// token): a name or an email address.
    pub name: Option<String>,
    /// The models the account may use, when the provider lists them.
    pub models: Vec<String>,
}

/// Who a sign-in belongs to, from the provider's verified ID token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanIdentity {
    /// The provider's stable id for the account (`sub`).
    pub subject: String,
    /// A name or an email address to show; may be empty.
    pub name: String,
}

/// What the secret store keeps for a plan: the client id Bardo registered
/// (or was issued) at sign-in and the tokens it got; for a provider with
/// OpenID Connect, also the verified identity, the granted scopes and the
/// ID token to send back at the next sign-in.
#[derive(Clone, PartialEq, Eq)]
pub struct PlanSession {
    client_id: String,
    tokens: TokenSet,
    identity: Option<PlanIdentity>,
    scopes: Vec<String>,
    id_token: Option<SecretText>,
}

impl PlanSession {
    const FORMAT: &str = "bardo-plan-1";
    const FORMAT_2: &str = "bardo-plan-2";
    /// A session is kept over as many secret store credentials as it needs
    /// (`TokenSet::MAX_STORED_BYTES` each), up to this many bytes.
    pub const MAX_STORED_BYTES: usize = 8 * TokenSet::MAX_STORED_BYTES;

    /// `None` when the client id is empty or has characters a client id
    /// never has.
    pub fn new(client_id: &str, tokens: TokenSet) -> Option<Self> {
        is_client_id(client_id).then(|| Self {
            client_id: client_id.to_owned(),
            tokens,
            identity: None,
            scopes: Vec::new(),
            id_token: None,
        })
    }

    /// The same session with what an OpenID Connect sign-in adds. `None`
    /// when a part has characters it never has.
    pub fn with_sign_in(
        self,
        identity: PlanIdentity,
        scopes: Vec<String>,
        id_token: Option<SecretText>,
    ) -> Option<Self> {
        let fits = is_line(&identity.subject)
            && !identity.subject.is_empty()
            && is_line(&identity.name)
            && scopes
                .iter()
                .all(|scope| !scope.is_empty() && scope.chars().all(|c| c.is_ascii_graphic()))
            && id_token
                .as_ref()
                .is_none_or(|token| is_token_text(token.expose()));
        fits.then_some(Self {
            identity: Some(identity),
            scopes,
            id_token,
            ..self
        })
    }

    pub fn client_id(&self) -> &str {
        &self.client_id
    }

    pub fn tokens(&self) -> &TokenSet {
        &self.tokens
    }

    pub fn identity(&self) -> Option<&PlanIdentity> {
        self.identity.as_ref()
    }

    /// The scopes the sign-in granted, when the provider says.
    pub fn scopes(&self) -> &[String] {
        &self.scopes
    }

    pub fn id_token(&self) -> Option<&str> {
        self.id_token.as_ref().map(SecretText::expose)
    }

    /// The same client with renewed tokens, and the scopes the renewal
    /// granted when it names them.
    pub fn with_tokens(&self, tokens: TokenSet) -> Self {
        Self {
            tokens,
            ..self.clone()
        }
    }

    /// `with_tokens`, keeping the scopes a renewal granted when it names
    /// them (they replace the earlier ones together with the tokens).
    pub fn renewed(&self, tokens: TokenSet, scopes: &[String]) -> Self {
        let mut renewed = self.with_tokens(tokens);
        if !scopes.is_empty() && !renewed.scopes.is_empty() {
            renewed.scopes = scopes.to_vec();
        }
        renewed
    }

    /// The form the secret store keeps: the format, the client id, for an
    /// OpenID Connect sign-in its subject, name, scopes and ID token, then
    /// the token set as `TokenSet::encode` writes it. Over
    /// `MAX_STORED_BYTES` it is refused.
    pub fn encode(&self) -> Result<Zeroizing<String>, crate::TokenSetTooLarge> {
        let tokens = self.tokens.encode_whole();
        let encoded = Zeroizing::new(match &self.identity {
            None => format!("{}\n{}\n{}", Self::FORMAT, self.client_id, *tokens),
            Some(identity) => format!(
                "{}\n{}\n{}\n{}\n{}\n{}\n{}",
                Self::FORMAT_2,
                self.client_id,
                identity.subject,
                identity.name,
                self.scopes.join(" "),
                self.id_token().unwrap_or_default(),
                *tokens
            ),
        });
        if encoded.len() > Self::MAX_STORED_BYTES {
            return Err(crate::TokenSetTooLarge {
                bytes: encoded.len(),
                max: Self::MAX_STORED_BYTES,
            });
        }
        Ok(encoded)
    }

    /// Reads what `encode` wrote; `None` for anything else.
    pub fn decode(stored: &str) -> Option<Self> {
        let (format, rest) = stored.split_once('\n')?;
        let (client_id, rest) = rest.split_once('\n')?;
        if format == Self::FORMAT {
            return Self::new(client_id, TokenSet::decode(rest)?);
        }
        if format != Self::FORMAT_2 {
            return None;
        }
        let mut parts = rest.splitn(5, '\n');
        let (subject, name, scopes, id_token, tokens) = (
            parts.next()?,
            parts.next()?,
            parts.next()?,
            parts.next()?,
            parts.next()?,
        );
        Self::new(client_id, TokenSet::decode(tokens)?)?.with_sign_in(
            PlanIdentity {
                subject: subject.to_owned(),
                name: name.to_owned(),
            },
            scopes.split_whitespace().map(str::to_owned).collect(),
            (!id_token.is_empty()).then(|| SecretText::new(id_token)),
        )
    }

    /// Every string the redactor must mask.
    pub fn sensitive_parts(&self) -> Vec<&str> {
        let mut parts = self.tokens.sensitive_parts();
        parts.extend(self.id_token());
        parts
    }
}

impl fmt::Debug for PlanSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PlanSession")
            .field("client_id", &self.client_id)
            .field("tokens", &self.tokens)
            .field("signed_in", &self.identity.is_some())
            .finish_non_exhaustive()
    }
}

/// Client ids are short identifiers; anything with spaces, line breaks or
/// past a few hundred characters is not one.
fn is_client_id(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 256
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-._~:".contains(c))
}

/// One line of text a provider gave: no line breaks or control characters,
/// and short.
fn is_line(text: &str) -> bool {
    text.len() <= 320 && !text.chars().any(char::is_control)
}

fn is_token_text(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_ascii_graphic())
}

/// What a sign-in's consent address needs beyond the client id.
#[derive(Debug, Clone, Copy)]
pub struct SignInContext<'a> {
    /// Where the provider sends the browser back.
    pub redirect_uri: &'a str,
    /// The sign-in kept before, for a provider that is told about it (the
    /// ChatGPT plan's saved client id and ID token).
    pub earlier: Option<&'a PlanSession>,
    /// This computer's id, for a provider that asks for one
    /// (`PlanSignIn::needs_host_id`).
    pub host_id: Option<&'a str>,
}

/// The consent address and what the app keeps to finish the sign-in: the
/// `state` and PKCE verifier, and the OpenID Connect `nonce` the ID token
/// must carry back.
#[derive(Debug, Clone)]
pub struct PlanConsentRequest {
    pub consent: ConsentRequest,
    pub nonce: Option<SecretText>,
}

/// What a code exchange gave: the tokens, the client id to keep (the one
/// registered, or the one the provider issued with the code), and for an
/// OpenID Connect sign-in the verified identity and its ID token.
#[derive(Debug, Clone)]
pub struct PlanGrant {
    pub tokens: TokenGrant,
    pub client_id: String,
    pub identity: Option<PlanIdentity>,
    pub id_token: Option<SecretText>,
}

/// A provider's sign-in (ADR-0028, ADR-0061). Calls the provider and
/// blocks, so the app runs it off the UI thread.
pub trait PlanSignIn: Send + Sync {
    fn provider(&self) -> Provider;

    /// The path the provider sends the browser back to on the loopback
    /// listener.
    fn redirect_path(&self) -> &'static str {
        "/callback"
    }

    /// Whether the consent address carries this computer's id.
    fn needs_host_id(&self) -> bool {
        false
    }

    /// Whether Bardo reads the plan (`account`) when it starts, so the card
    /// shows at once whether it still works.
    fn reads_at_start(&self) -> bool {
        false
    }

    /// The scopes a sign-in must have granted for the plan to be used.
    /// Checked when the sign-in is kept and at every check.
    fn required_scopes(&self) -> &'static [&'static str] {
        &[]
    }

    /// The client id the consent goes out with: Bardo registered as a
    /// client that returns to `redirect_uri` (dynamic client
    /// registration), or a provider's own first-sign-in client and, at a
    /// later sign-in, the client id it issued then (`earlier`).
    fn register(
        &self,
        redirect_uri: &str,
        earlier: Option<&PlanSession>,
    ) -> Result<String, SignInFailure>;

    /// A fresh PKCE verifier, `state` and nonce, and the consent address
    /// that carries them.
    fn consent_request(&self, client_id: &str, context: &SignInContext<'_>) -> PlanConsentRequest;

    /// Trades the code the callback brought for tokens, and checks what
    /// came with them (the issued client id, the ID token, the scopes)
    /// before anything is kept.
    fn exchange(
        &self,
        client_id: &str,
        answer: &ConsentAnswer,
        request: &PlanConsentRequest,
        context: &SignInContext<'_>,
    ) -> Result<PlanGrant, SignInFailure>;

    /// Renews the tokens. The grant replaces the access token, and the
    /// refresh token when it carries one.
    fn refresh(&self, client_id: &str, refresh_token: &str) -> Result<TokenGrant, SignInFailure>;

    /// The plan and what the access token reaches. Never uses any of the
    /// plan: Bardo reads it when it starts.
    fn account(&self, access_token: &str) -> Result<PlanAccount, SignInFailure>;

    /// What the user's **Check** sends beyond `account`, when only a
    /// finished request proves the plan can be used (the ChatGPT plan: one
    /// tiny request). Nothing by default.
    fn prove(&self, _access_token: &str) -> Result<(), SignInFailure> {
        Ok(())
    }

    /// Asks the provider to end the sign-in Bardo has just forgotten
    /// (also the tokens of a sign-in it refused to keep).
    /// Nothing by default.
    fn revoke(&self, _client_id: &str, _refresh_token: &str) -> Result<(), SignInFailure> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use super::*;

    fn tokens() -> TokenSet {
        TokenSet::granted(
            &TokenGrant {
                access_token: SecretText::new("access-0001"),
                refresh_token: Some(SecretText::new("refresh-0001")),
                expires_in: Duration::from_secs(3_600),
                scopes: vec!["openid".into()],
            },
            SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000),
        )
    }

    #[test]
    fn credits_keep_half_credits_and_print_without_trailing_zeros() {
        assert_eq!(Credits::from_number(17.5).unwrap().to_string(), "17.5");
        assert_eq!(Credits::from_number(10.0).unwrap().to_string(), "10");
        assert_eq!(Credits::from_number(0.25).unwrap().to_string(), "0.25");
        assert_eq!(Credits::from_number(0.001).unwrap().hundredths(), 1);
        assert_eq!(Credits::from_number(-1.0), None);
        assert_eq!(Credits::from_number(f64::NAN), None);
    }

    #[test]
    fn a_session_round_trips_through_the_secret_store_form() {
        let session = PlanSession::new("bardoTestClient1", tokens()).unwrap();
        let stored = session.encode().unwrap();
        assert!(stored.starts_with("bardo-plan-1\nbardoTestClient1\nbardo-tokens-1\n"));
        assert_eq!(PlanSession::decode(&stored), Some(session));
        assert_eq!(PlanSession::decode("bardo-tokens-1\n1\na\nb"), None);
        assert_eq!(PlanSession::decode(""), None);
    }

    #[test]
    fn a_signed_in_session_keeps_its_identity_scopes_and_id_token() {
        let session = PlanSession::new("oaiapp_1", tokens())
            .unwrap()
            .with_sign_in(
                PlanIdentity {
                    subject: "user-123".into(),
                    name: "pat@example.com".into(),
                },
                vec!["openid".into(), "chatgpt.tokens.use.direct".into()],
                Some(SecretText::new("id-token-0001")),
            )
            .unwrap();
        let stored = session.encode().unwrap();
        assert!(stored.starts_with("bardo-plan-2\noaiapp_1\nuser-123\npat@example.com\n"));
        let read = PlanSession::decode(&stored).unwrap();
        assert_eq!(read, session);
        assert_eq!(read.id_token(), Some("id-token-0001"));
        assert!(read.sensitive_parts().contains(&"id-token-0001"));
        assert!(!format!("{read:?}").contains("id-token-0001"));
    }

    #[test]
    fn a_session_may_be_longer_than_one_credential_but_not_without_end() {
        let long = |bytes: usize| {
            TokenSet::granted(
                &TokenGrant {
                    access_token: SecretText::new("a".repeat(bytes)),
                    refresh_token: Some(SecretText::new("refresh")),
                    expires_in: Duration::from_secs(60),
                    scopes: vec![],
                },
                SystemTime::UNIX_EPOCH,
            )
        };
        let session = PlanSession::new("c", long(4_000)).unwrap();
        assert!(session.encode().unwrap().len() > TokenSet::MAX_STORED_BYTES);
        assert!(
            PlanSession::new("c", long(PlanSession::MAX_STORED_BYTES))
                .unwrap()
                .encode()
                .is_err()
        );
    }

    #[test]
    fn identity_lines_have_no_breaks() {
        let session = PlanSession::new("c", tokens()).unwrap();
        let identity = |name: &str| PlanIdentity {
            subject: "s".into(),
            name: name.into(),
        };
        assert!(
            session
                .clone()
                .with_sign_in(identity("a\nb"), vec![], None)
                .is_none()
        );
        assert!(
            session
                .clone()
                .with_sign_in(identity("ok"), vec!["a b".into()], None)
                .is_none()
        );
        assert!(session.with_sign_in(identity("ok"), vec![], None).is_some());
    }

    #[test]
    fn client_ids_are_identifiers() {
        assert!(PlanSession::new("abc-123_x", tokens()).is_some());
        assert!(PlanSession::new("", tokens()).is_none());
        assert!(PlanSession::new("a b", tokens()).is_none());
        assert!(PlanSession::new("a\nb", tokens()).is_none());
    }

    #[test]
    fn debug_never_shows_the_tokens() {
        let session = PlanSession::new("client", tokens()).unwrap();
        let shown = format!("{session:?}");
        assert!(!shown.contains("access-0001") && !shown.contains("refresh-0001"));
    }
}
