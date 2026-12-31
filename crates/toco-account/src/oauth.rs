//! Official Microsoft OAuth 2.0 (PKCE + Device Code fallback) → Xbox Live → XSTS →
//! Minecraft Services → Entitlement Check → Profile chain.
//!
//! Reference: <https://minecraft.wiki/w/Microsoft_Authentication_Scheme>
//!
//! Enforces rule 4 & 7:
//! - Only verified original accounts owning `game_minecraft` or `product_minecraft` succeed.
//! - Only the Microsoft refresh token is stored in [`TokenVault`]; the Minecraft access token
//!   lives strictly in memory inside [`ActiveSession`].

use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use crate::pkce::{PkcePair, url_decode, url_encode};
use crate::vault::{SecretString, TokenVault};
use crate::{AuthError, VerifiedAccount};

/// Maximum HTTP response payload accepted from auth endpoints (256 KiB).
const MAX_AUTH_RESPONSE_BYTES: usize = 256 * 1024;
/// Maximum size accepted for a loopback OAuth redirect HTTP request (8 KiB).
const MAX_CALLBACK_REQUEST_BYTES: usize = 8 * 1024;
/// Required OAuth scope for Xbox Live sign-in + refresh token.
pub const OAUTH_SCOPE: &str = "XboxLive.signin offline_access";

/// Endpoints for the Microsoft → Xbox → Minecraft authentication chain.
#[derive(Debug, Clone)]
pub struct AuthEndpoints {
    pub ms_authorize_url: String,
    pub ms_token_url: String,
    pub ms_device_code_url: String,
    pub xbl_authenticate_url: String,
    pub xsts_authorize_url: String,
    pub mc_login_xbox_url: String,
    pub mc_entitlements_url: String,
    pub mc_profile_url: String,
}

impl Default for AuthEndpoints {
    fn default() -> Self {
        Self {
            ms_authorize_url: "https://login.microsoftonline.com/consumers/oauth2/v2.0/authorize"
                .to_string(),
            ms_token_url: "https://login.microsoftonline.com/consumers/oauth2/v2.0/token"
                .to_string(),
            ms_device_code_url:
                "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode".to_string(),
            xbl_authenticate_url: "https://user.auth.xboxlive.com/user/authenticate".to_string(),
            xsts_authorize_url: "https://xsts.auth.xboxlive.com/xsts/authorize".to_string(),
            mc_login_xbox_url: "https://api.minecraftservices.com/authentication/login_with_xbox"
                .to_string(),
            mc_entitlements_url: "https://api.minecraftservices.com/entitlements/mcstore"
                .to_string(),
            mc_profile_url: "https://api.minecraftservices.com/minecraft/profile".to_string(),
        }
    }
}

/// Configuration for the Microsoft authentication client.
#[derive(Debug, Clone)]
pub struct MicrosoftAuthConfig {
    /// Azure Application (client) ID registered by the project owner.
    pub client_id: String,
    pub endpoints: AuthEndpoints,
    pub timeout: Duration,
}

impl MicrosoftAuthConfig {
    /// Builds a config using `TOCO_MSA_CLIENT_ID` from the environment (if present).
    pub fn from_env() -> Self {
        let client_id = std::env::var("TOCO_MSA_CLIENT_ID")
            .ok()
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        Self {
            client_id,
            endpoints: AuthEndpoints::default(),
            timeout: Duration::from_secs(20),
        }
    }

    pub fn with_client_id(client_id: impl Into<String>) -> Self {
        Self {
            client_id: client_id.into(),
            endpoints: AuthEndpoints::default(),
            timeout: Duration::from_secs(20),
        }
    }
}

/// In-memory authenticated Minecraft session (access token is NEVER written to disk).
#[derive(Clone)]
pub struct ActiveSession {
    pub account: VerifiedAccount,
    mc_access_token: SecretString,
    pub expires_in_secs: u64,
}

impl ActiveSession {
    pub fn new(
        account: VerifiedAccount,
        mc_access_token: SecretString,
        expires_in_secs: u64,
    ) -> Self {
        Self {
            account,
            mc_access_token,
            expires_in_secs,
        }
    }

    /// Returns the in-memory Minecraft access token strictly for Mojang sessionserver join.
    pub fn access_token(&self) -> &SecretString {
        &self.mc_access_token
    }

    /// Returns the player's undashed 32-character UUID as expected by `sessionserver.mojang.com`.
    pub fn undashed_uuid(&self) -> String {
        self.account.uuid.replace('-', "")
    }
}

impl std::fmt::Debug for ActiveSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ActiveSession")
            .field("account", &self.account)
            .field("mc_access_token", &"[REDACTED]")
            .field("expires_in_secs", &self.expires_in_secs)
            .finish()
    }
}

/// Handle for an in-flight browser PKCE login waiting on a local `127.0.0.1` callback.
pub struct PendingBrowserAuth {
    pub authorize_url: String,
    pub redirect_uri: String,
    pkce: PkcePair,
    listener: TcpListener,
}

/// Device code challenge shown to the user when browser redirect fallback is used.
#[derive(Debug, Clone, Deserialize)]
pub struct DeviceCodeChallenge {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    #[serde(default = "default_poll_interval")]
    pub interval: u64,
    #[serde(default)]
    pub message: String,
}

const fn default_poll_interval() -> u64 {
    5
}

/// Async Microsoft + Xbox + Minecraft authentication client.
pub struct MicrosoftAuthenticator {
    config: MicrosoftAuthConfig,
    http: reqwest::Client,
}

impl MicrosoftAuthenticator {
    pub fn new(config: MicrosoftAuthConfig) -> Result<Self, AuthError> {
        let http = reqwest::Client::builder()
            .timeout(config.timeout)
            .user_agent("TocoClient/0.1 (Minecraft 1.8.9 Native)")
            .build()
            .map_err(|_| AuthError::Offline)?;
        Ok(Self { config, http })
    }

    fn require_client_id(&self) -> Result<&str, AuthError> {
        if self.config.client_id.trim().is_empty() {
            return Err(AuthError::ClientIdNotConfigured);
        }
        Ok(self.config.client_id.trim())
    }

    /// Starts the primary browser OAuth 2.0 + PKCE flow bound to an ephemeral loopback port.
    pub async fn begin_browser_pkce(&self) -> Result<PendingBrowserAuth, AuthError> {
        let client_id = self.require_client_id()?;
        let pkce = PkcePair::generate()?;
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|err| AuthError::LocalCallbackFailed(err.to_string()))?;
        let port = listener
            .local_addr()
            .map_err(|err| AuthError::LocalCallbackFailed(err.to_string()))?
            .port();
        let redirect_uri = format!("http://127.0.0.1:{port}/callback");

        let authorize_url = format!(
            "{}?client_id={}&response_type=code&redirect_uri={}&response_mode=query&scope={}&code_challenge={}&code_challenge_method=S256&state={}&prompt=select_account",
            self.config.endpoints.ms_authorize_url,
            url_encode(client_id),
            url_encode(&redirect_uri),
            url_encode(OAUTH_SCOPE),
            url_encode(&pkce.challenge),
            url_encode(&pkce.state),
        );

        Ok(PendingBrowserAuth {
            authorize_url,
            redirect_uri,
            pkce,
            listener,
        })
    }

    /// Waits for the browser redirect on `127.0.0.1`, exchanges the code, stores the refresh
    /// token in `vault`, and verifies Minecraft Java ownership.
    pub async fn finish_browser_pkce(
        &self,
        pending: PendingBrowserAuth,
        vault: &dyn TokenVault,
        wait_timeout: Duration,
    ) -> Result<ActiveSession, AuthError> {
        let code =
            wait_for_loopback_code(pending.listener, &pending.pkce.state, wait_timeout).await?;
        let client_id = self.require_client_id()?;

        let form = format!(
            "client_id={}&grant_type=authorization_code&code={}&redirect_uri={}&code_verifier={}&scope={}",
            url_encode(client_id),
            url_encode(&code),
            url_encode(&pending.redirect_uri),
            url_encode(&pending.pkce.verifier),
            url_encode(OAUTH_SCOPE),
        );

        let token = self.post_ms_token_form(&form).await?;
        if let Some(refresh) = &token.refresh_token {
            vault
                .save_refresh_token(&SecretString::new(refresh.clone()))
                .map_err(|err| AuthError::VaultFailed(err.to_string()))?;
        }
        self.complete_minecraft_chain(&SecretString::new(token.access_token))
            .await
    }

    /// Starts the Device Code fallback flow when browser loopback redirect is unavailable.
    pub async fn begin_device_code(&self) -> Result<DeviceCodeChallenge, AuthError> {
        let client_id = self.require_client_id()?;
        let body = format!(
            "client_id={}&scope={}",
            url_encode(client_id),
            url_encode(OAUTH_SCOPE)
        );
        let resp = self
            .http
            .post(&self.config.endpoints.ms_device_code_url)
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(body)
            .send()
            .await
            .map_err(|_| AuthError::Offline)?;

        let status = resp.status();
        let bytes = read_bounded_bytes(resp).await?;
        if !status.is_success() {
            return Err(AuthError::Protocol(format!(
                "device code request failed (HTTP {})",
                status.as_u16()
            )));
        }
        serde_json::from_slice(&bytes)
            .map_err(|_| AuthError::Protocol("invalid device code response".to_string()))
    }

    /// Polls the Device Code token endpoint until approved, declined, or expired.
    pub async fn poll_device_code(
        &self,
        challenge: &DeviceCodeChallenge,
        vault: &dyn TokenVault,
    ) -> Result<ActiveSession, AuthError> {
        let client_id = self.require_client_id()?;
        let mut interval = Duration::from_secs(challenge.interval.max(1));
        let deadline =
            tokio::time::Instant::now() + Duration::from_secs(challenge.expires_in.min(900));

        loop {
            if tokio::time::Instant::now() >= deadline {
                return Err(AuthError::TimedOut);
            }
            tokio::time::sleep(interval).await;

            let form = format!(
                "client_id={}&grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Adevice_code&device_code={}",
                url_encode(client_id),
                url_encode(&challenge.device_code),
            );
            let resp = self
                .http
                .post(&self.config.endpoints.ms_token_url)
                .header("Content-Type", "application/x-www-form-urlencoded")
                .body(form)
                .send()
                .await
                .map_err(|_| AuthError::Offline)?;

            let status = resp.status();
            let bytes = read_bounded_bytes(resp).await?;
            if status.is_success() {
                let token: MsTokenResponse = serde_json::from_slice(&bytes).map_err(|_| {
                    AuthError::Protocol("invalid Microsoft token payload".to_string())
                })?;
                if let Some(refresh) = &token.refresh_token {
                    vault
                        .save_refresh_token(&SecretString::new(refresh.clone()))
                        .map_err(|err| AuthError::VaultFailed(err.to_string()))?;
                }
                return self
                    .complete_minecraft_chain(&SecretString::new(token.access_token))
                    .await;
            }

            let err_body: MsErrorResponse = serde_json::from_slice(&bytes).unwrap_or_default();
            match err_body.error.as_deref() {
                Some("authorization_pending") => continue,
                Some("slow_down") => {
                    interval += Duration::from_secs(5);
                    continue;
                }
                Some("authorization_declined") => return Err(AuthError::Cancelled),
                Some("expired_token") => return Err(AuthError::TimedOut),
                _ => {
                    return Err(AuthError::Protocol(format!(
                        "device code polling failed (HTTP {})",
                        status.as_u16()
                    )));
                }
            }
        }
    }

    /// Restores a verified Minecraft session using only the refresh token stored in `vault`.
    pub async fn restore_from_vault(
        &self,
        vault: &dyn TokenVault,
    ) -> Result<Option<ActiveSession>, AuthError> {
        let Some(refresh_token) = vault
            .load_refresh_token()
            .map_err(|err| AuthError::VaultFailed(err.to_string()))?
        else {
            return Ok(None);
        };
        let client_id = self.require_client_id()?;
        let form = format!(
            "client_id={}&grant_type=refresh_token&refresh_token={}&scope={}",
            url_encode(client_id),
            url_encode(refresh_token.expose_secret()),
            url_encode(OAUTH_SCOPE),
        );
        let token = self.post_ms_token_form(&form).await?;
        if let Some(rotated) = &token.refresh_token {
            vault
                .save_refresh_token(&SecretString::new(rotated.clone()))
                .map_err(|err| AuthError::VaultFailed(err.to_string()))?;
        }
        let session = self
            .complete_minecraft_chain(&SecretString::new(token.access_token))
            .await?;
        Ok(Some(session))
    }

    /// Executes Xbox Live → XSTS → Minecraft login → Entitlements → Profile verification.
    pub async fn complete_minecraft_chain(
        &self,
        ms_access_token: &SecretString,
    ) -> Result<ActiveSession, AuthError> {
        let (xbl_token, uhs) = self.authenticate_xbox_live(ms_access_token).await?;
        let xsts_token = self.authorize_xsts(&xbl_token).await?;
        let (mc_token, expires_in) = self.login_minecraft_with_xbox(&uhs, &xsts_token).await?;
        self.verify_entitlement(&mc_token).await?;
        let account = self.fetch_minecraft_profile(&mc_token).await?;
        Ok(ActiveSession::new(account, mc_token, expires_in))
    }

    async fn post_ms_token_form(&self, form: &str) -> Result<MsTokenResponse, AuthError> {
        let resp = self
            .http
            .post(&self.config.endpoints.ms_token_url)
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(form.to_string())
            .send()
            .await
            .map_err(|_| AuthError::Offline)?;
        let status = resp.status();
        let bytes = read_bounded_bytes(resp).await?;
        if !status.is_success() {
            return Err(AuthError::Protocol(format!(
                "Microsoft OAuth token exchange failed (HTTP {})",
                status.as_u16()
            )));
        }
        serde_json::from_slice(&bytes)
            .map_err(|_| AuthError::Protocol("invalid Microsoft token JSON".to_string()))
    }

    async fn authenticate_xbox_live(
        &self,
        ms_access_token: &SecretString,
    ) -> Result<(SecretString, String), AuthError> {
        let req_body = XblRequest {
            properties: XblProperties {
                auth_method: "RPS",
                site_name: "user.auth.xboxlive.com",
                rps_ticket: format!("d={}", ms_access_token.expose_secret()),
            },
            relying_party: "http://auth.xboxlive.com",
            token_type: "JWT",
        };
        let payload = serde_json::to_vec(&req_body)
            .map_err(|_| AuthError::Protocol("failed to encode XBL request".to_string()))?;

        let resp = self
            .http
            .post(&self.config.endpoints.xbl_authenticate_url)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json")
            .body(payload)
            .send()
            .await
            .map_err(|_| AuthError::Offline)?;
        let status = resp.status();
        let bytes = read_bounded_bytes(resp).await?;
        if !status.is_success() {
            return Err(AuthError::Protocol(format!(
                "Xbox Live authentication failed (HTTP {})",
                status.as_u16()
            )));
        }
        let parsed: XblResponse = serde_json::from_slice(&bytes)
            .map_err(|_| AuthError::Protocol("invalid Xbox Live JSON".to_string()))?;
        let uhs = parsed
            .display_claims
            .xui
            .into_iter()
            .next()
            .map(|c| c.uhs)
            .filter(|u| !u.is_empty())
            .ok_or_else(|| AuthError::Protocol("missing Xbox user hash (uhs)".to_string()))?;
        Ok((SecretString::new(parsed.token), uhs))
    }

    async fn authorize_xsts(&self, xbl_token: &SecretString) -> Result<SecretString, AuthError> {
        let req_body = XstsRequest {
            properties: XstsProperties {
                sandbox_id: "RETAIL",
                user_tokens: vec![xbl_token.expose_secret().to_string()],
            },
            relying_party: "rp://api.minecraftservices.com/",
            token_type: "JWT",
        };
        let payload = serde_json::to_vec(&req_body)
            .map_err(|_| AuthError::Protocol("failed to encode XSTS request".to_string()))?;

        let resp = self
            .http
            .post(&self.config.endpoints.xsts_authorize_url)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json")
            .body(payload)
            .send()
            .await
            .map_err(|_| AuthError::Offline)?;
        let status = resp.status();
        let bytes = read_bounded_bytes(resp).await?;
        if !status.is_success() {
            if let Ok(xerr) = serde_json::from_slice::<XstsErrorResponse>(&bytes) {
                return Err(map_xsts_xerr(xerr.xerr));
            }
            return Err(AuthError::Protocol(format!(
                "XSTS authorization failed (HTTP {})",
                status.as_u16()
            )));
        }
        let parsed: XblResponse = serde_json::from_slice(&bytes)
            .map_err(|_| AuthError::Protocol("invalid XSTS response JSON".to_string()))?;
        Ok(SecretString::new(parsed.token))
    }

    async fn login_minecraft_with_xbox(
        &self,
        uhs: &str,
        xsts_token: &SecretString,
    ) -> Result<(SecretString, u64), AuthError> {
        let req_body = McXboxLoginRequest {
            identity_token: format!("XBL3.0 x={uhs};{}", xsts_token.expose_secret()),
        };
        let payload = serde_json::to_vec(&req_body).map_err(|_| {
            AuthError::Protocol("failed to encode Minecraft login request".to_string())
        })?;

        let resp = self
            .http
            .post(&self.config.endpoints.mc_login_xbox_url)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json")
            .body(payload)
            .send()
            .await
            .map_err(|_| AuthError::Offline)?;
        let status = resp.status();
        let bytes = read_bounded_bytes(resp).await?;
        if status.as_u16() == 403 {
            return Err(AuthError::AppApprovalPending);
        }
        if !status.is_success() {
            return Err(AuthError::Protocol(format!(
                "Minecraft authentication failed (HTTP {})",
                status.as_u16()
            )));
        }
        let parsed: McXboxLoginResponse = serde_json::from_slice(&bytes)
            .map_err(|_| AuthError::Protocol("invalid Minecraft auth JSON".to_string()))?;
        Ok((SecretString::new(parsed.access_token), parsed.expires_in))
    }

    async fn verify_entitlement(&self, mc_token: &SecretString) -> Result<(), AuthError> {
        let resp = self
            .http
            .get(&self.config.endpoints.mc_entitlements_url)
            .header(
                "Authorization",
                format!("Bearer {}", mc_token.expose_secret()),
            )
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|_| AuthError::Offline)?;
        let status = resp.status();
        let bytes = read_bounded_bytes(resp).await?;
        if status.as_u16() == 403 {
            return Err(AuthError::AppApprovalPending);
        }
        if !status.is_success() {
            return Err(AuthError::Protocol(format!(
                "entitlement check failed (HTTP {})",
                status.as_u16()
            )));
        }
        let parsed: McEntitlementsResponse = serde_json::from_slice(&bytes)
            .map_err(|_| AuthError::Protocol("invalid entitlements JSON".to_string()))?;
        let owns_java = parsed
            .items
            .iter()
            .any(|item| item.name == "product_minecraft" || item.name == "game_minecraft");
        if !owns_java {
            return Err(AuthError::MissingEntitlement);
        }
        Ok(())
    }

    async fn fetch_minecraft_profile(
        &self,
        mc_token: &SecretString,
    ) -> Result<VerifiedAccount, AuthError> {
        let resp = self
            .http
            .get(&self.config.endpoints.mc_profile_url)
            .header(
                "Authorization",
                format!("Bearer {}", mc_token.expose_secret()),
            )
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|_| AuthError::Offline)?;
        let status = resp.status();
        let bytes = read_bounded_bytes(resp).await?;
        if status.as_u16() == 404 {
            return Err(AuthError::MissingEntitlement);
        }
        if !status.is_success() {
            return Err(AuthError::Protocol(format!(
                "profile fetch failed (HTTP {})",
                status.as_u16()
            )));
        }
        let parsed: McProfileResponse = serde_json::from_slice(&bytes)
            .map_err(|_| AuthError::Protocol("invalid profile JSON".to_string()))?;
        if parsed.id.is_empty() || parsed.name.is_empty() {
            return Err(AuthError::MissingEntitlement);
        }
        Ok(VerifiedAccount {
            username: parsed.name,
            uuid: format_hyphenated_uuid(&parsed.id),
            owns_minecraft_java: true,
        })
    }
}

/// Maps official Xbox XSTS `XErr` numeric codes to localized domain errors.
pub fn map_xsts_xerr(xerr: u64) -> AuthError {
    match xerr {
        2148916233 => AuthError::MissingXboxProfile,
        2148916238 => AuthError::ChildAccountNoFamily,
        2148916235 => AuthError::Protocol("Xbox Live is not available in this region".to_string()),
        2148916236 | 2148916237 => {
            AuthError::Protocol("Microsoft account requires adult verification".to_string())
        }
        other => AuthError::Protocol(format!("Xbox XSTS error code {other}")),
    }
}

fn format_hyphenated_uuid(raw: &str) -> String {
    let clean: String = raw.chars().filter(|c| *c != '-').collect();
    if clean.len() == 32 {
        format!(
            "{}-{}-{}-{}-{}",
            &clean[0..8],
            &clean[8..12],
            &clean[12..16],
            &clean[16..20],
            &clean[20..32]
        )
    } else {
        raw.to_string()
    }
}

async fn read_bounded_bytes(mut resp: reqwest::Response) -> Result<Vec<u8>, AuthError> {
    let mut buf = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|_| AuthError::Offline)? {
        if buf.len().saturating_add(chunk.len()) > MAX_AUTH_RESPONSE_BYTES {
            return Err(AuthError::Protocol(
                "authentication response exceeded size limit".to_string(),
            ));
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(buf)
}

async fn wait_for_loopback_code(
    listener: TcpListener,
    expected_state: &str,
    wait_timeout: Duration,
) -> Result<String, AuthError> {
    let accept_res = tokio::time::timeout(wait_timeout, listener.accept())
        .await
        .map_err(|_| AuthError::TimedOut)?;
    let (mut stream, _) =
        accept_res.map_err(|err| AuthError::LocalCallbackFailed(err.to_string()))?;

    let mut req_buf = vec![0u8; MAX_CALLBACK_REQUEST_BYTES];
    let n = tokio::time::timeout(Duration::from_secs(5), stream.read(&mut req_buf))
        .await
        .map_err(|_| AuthError::TimedOut)?
        .map_err(|err| AuthError::LocalCallbackFailed(err.to_string()))?;
    let request = String::from_utf8_lossy(&req_buf[..n]);
    let first_line = request.lines().next().unwrap_or_default();
    let path = first_line.split_whitespace().nth(1).unwrap_or_default();
    let query = path.split_once('?').map(|(_, q)| q).unwrap_or_default();

    let mut code = None;
    let mut state = None;
    let mut oauth_err = None;
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            match k {
                "code" => code = Some(url_decode(v)),
                "state" => state = Some(url_decode(v)),
                "error" => oauth_err = Some(url_decode(v)),
                _ => {}
            }
        }
    }

    let success = oauth_err.is_none()
        && code.as_deref().is_some_and(|c| !c.is_empty())
        && state.as_deref() == Some(expected_state);

    let html = if success {
        "<!doctype html><html><body style='background:#0E1116;color:#F5F3EE;font-family:sans-serif;text-align:center;padding:48px'><h2>Toco Client</h2><p>Login concluido! Pode fechar esta aba e voltar ao Toco Client.</p></body></html>"
    } else {
        "<!doctype html><html><body style='background:#0E1116;color:#FF5C5C;font-family:sans-serif;text-align:center;padding:48px'><h2>Toco Client</h2><p>Nao foi possivel concluir o login. Volte ao Toco Client para tentar novamente.</p></body></html>"
    };
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        html.len(),
        html
    );
    let _ = stream.write_all(response.as_bytes()).await;
    let _ = stream.shutdown().await;

    if oauth_err.is_some() {
        return Err(AuthError::Cancelled);
    }
    if state.as_deref() != Some(expected_state) {
        return Err(AuthError::Protocol("OAuth state mismatch".to_string()));
    }
    code.filter(|c| !c.is_empty())
        .ok_or_else(|| AuthError::Protocol("missing authorization code".to_string()))
}

#[derive(Deserialize)]
struct MsTokenResponse {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
}

#[derive(Default, Deserialize)]
struct MsErrorResponse {
    #[serde(default)]
    error: Option<String>,
}

#[derive(Serialize)]
struct XblRequest<'a> {
    #[serde(rename = "Properties")]
    properties: XblProperties<'a>,
    #[serde(rename = "RelyingParty")]
    relying_party: &'a str,
    #[serde(rename = "TokenType")]
    token_type: &'a str,
}

#[derive(Serialize)]
struct XblProperties<'a> {
    #[serde(rename = "AuthMethod")]
    auth_method: &'a str,
    #[serde(rename = "SiteName")]
    site_name: &'a str,
    #[serde(rename = "RpsTicket")]
    rps_ticket: String,
}

#[derive(Deserialize)]
struct XblResponse {
    #[serde(rename = "Token")]
    token: String,
    #[serde(rename = "DisplayClaims")]
    display_claims: XblDisplayClaims,
}

#[derive(Deserialize)]
struct XblDisplayClaims {
    xui: Vec<XblXuiClaim>,
}

#[derive(Deserialize)]
struct XblXuiClaim {
    uhs: String,
}

#[derive(Serialize)]
struct XstsRequest<'a> {
    #[serde(rename = "Properties")]
    properties: XstsProperties<'a>,
    #[serde(rename = "RelyingParty")]
    relying_party: &'a str,
    #[serde(rename = "TokenType")]
    token_type: &'a str,
}

#[derive(Serialize)]
struct XstsProperties<'a> {
    #[serde(rename = "SandboxId")]
    sandbox_id: &'a str,
    #[serde(rename = "UserTokens")]
    user_tokens: Vec<String>,
}

#[derive(Deserialize)]
struct XstsErrorResponse {
    #[serde(rename = "XErr")]
    xerr: u64,
}

#[derive(Serialize)]
struct McXboxLoginRequest {
    #[serde(rename = "identityToken")]
    identity_token: String,
}

#[derive(Deserialize)]
struct McXboxLoginResponse {
    access_token: String,
    #[serde(default = "default_mc_expires")]
    expires_in: u64,
}

const fn default_mc_expires() -> u64 {
    86_400
}

#[derive(Deserialize)]
struct McEntitlementsResponse {
    #[serde(default)]
    items: Vec<McEntitlementItem>,
}

#[derive(Deserialize)]
struct McEntitlementItem {
    name: String,
}

#[derive(Deserialize)]
struct McProfileResponse {
    id: String,
    name: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::MemoryTokenVault;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    async fn spawn_mock_auth_server(
        entitlement_owned: bool,
        mc_login_status: u16,
        xsts_xerr: Option<u64>,
    ) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await;
        assert!(listener.is_ok());
        let Ok(listener) = listener else {
            return String::new();
        };
        let addr = listener
            .local_addr()
            .ok()
            .map(|a| a.to_string())
            .unwrap_or_default();

        tokio::spawn(async move {
            for _ in 0..8 {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let mut buf = vec![0u8; 8192];
                let Ok(n) = sock.read(&mut buf).await else {
                    continue;
                };
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or_default();

                let (status, body) = match path {
                    "/token" => (
                        200u16,
                        r#"{"access_token":"ms_tok_123","refresh_token":"ms_ref_456"}"#.to_string(),
                    ),
                    "/xbl" => (
                        200,
                        r#"{"Token":"xbl_tok","DisplayClaims":{"xui":[{"uhs":"uhs_999"}]}}"#
                            .to_string(),
                    ),
                    "/xsts" => {
                        if let Some(code) = xsts_xerr {
                            (401, format!(r#"{{"XErr":{code}}}"#))
                        } else {
                            (
                                200,
                                r#"{"Token":"xsts_tok","DisplayClaims":{"xui":[{"uhs":"uhs_999"}]}}"#
                                    .to_string(),
                            )
                        }
                    }
                    "/mc_login" => {
                        if mc_login_status != 200 {
                            (mc_login_status, r#"{"error":"Forbidden"}"#.to_string())
                        } else {
                            (
                                200,
                                r#"{"access_token":"mc_tok_secret","expires_in":86400}"#
                                    .to_string(),
                            )
                        }
                    }
                    "/entitlements" => {
                        if entitlement_owned {
                            (200, r#"{"items":[{"name":"game_minecraft"}]}"#.to_string())
                        } else {
                            (200, r#"{"items":[]}"#.to_string())
                        }
                    }
                    "/profile" => (
                        200,
                        r#"{"id":"11111111222233334444555555555555","name":"TocoOriginal"}"#
                            .to_string(),
                    ),
                    _ => (404, "{}".to_string()),
                };

                let resp = format!(
                    "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = sock.write_all(resp.as_bytes()).await;
                let _ = sock.shutdown().await;
            }
        });

        format!("http://{addr}")
    }

    fn mock_config(base: &str) -> MicrosoftAuthConfig {
        MicrosoftAuthConfig {
            client_id: "00000000-0000-0000-0000-000000000001".to_string(),
            endpoints: AuthEndpoints {
                ms_authorize_url: format!("{base}/authorize"),
                ms_token_url: format!("{base}/token"),
                ms_device_code_url: format!("{base}/devicecode"),
                xbl_authenticate_url: format!("{base}/xbl"),
                xsts_authorize_url: format!("{base}/xsts"),
                mc_login_xbox_url: format!("{base}/mc_login"),
                mc_entitlements_url: format!("{base}/entitlements"),
                mc_profile_url: format!("{base}/profile"),
            },
            timeout: Duration::from_secs(5),
        }
    }

    #[tokio::test]
    async fn full_pkce_chain_verifies_entitlement_and_saves_only_refresh_token() {
        let base = spawn_mock_auth_server(true, 200, None).await;
        let auth = MicrosoftAuthenticator::new(mock_config(&base));
        assert!(auth.is_ok());
        let Ok(auth) = auth else { return };

        let pending = auth.begin_browser_pkce().await;
        assert!(pending.is_ok());
        let Ok(pending) = pending else { return };

        let redirect_uri = pending.redirect_uri.clone();
        let state = pending.pkce.state.clone();
        // Simulate system browser redirect hitting the local loopback listener
        tokio::spawn(async move {
            let url = format!("{redirect_uri}?code=test_code_abc&state={state}");
            let _ = reqwest::get(url).await;
        });

        let vault = MemoryTokenVault::new();
        let session = auth
            .finish_browser_pkce(pending, &vault, Duration::from_secs(5))
            .await;
        assert!(session.is_ok(), "auth failed: {:?}", session.as_ref().err());
        if let Ok(sess) = session {
            assert_eq!(sess.account.username, "TocoOriginal");
            assert_eq!(sess.account.uuid, "11111111-2222-3333-4444-555555555555");
            assert!(sess.account.owns_minecraft_java);
            assert_eq!(sess.undashed_uuid(), "11111111222233334444555555555555");
            assert!(!format!("{sess:?}").contains("mc_tok_secret"));
        }

        // Vault stores ONLY the Microsoft refresh token
        assert_eq!(
            vault
                .load_refresh_token()
                .ok()
                .flatten()
                .map(|s| s.expose_secret().to_string()),
            Some("ms_ref_456".to_string())
        );
    }

    #[tokio::test]
    async fn maps_missing_entitlement_app_403_and_xsts_errors() {
        let base_no_game = spawn_mock_auth_server(false, 200, None).await;
        if let Ok(auth) = MicrosoftAuthenticator::new(mock_config(&base_no_game)) {
            let res = auth
                .complete_minecraft_chain(&SecretString::new("ms_tok"))
                .await;
            assert_eq!(res.err(), Some(AuthError::MissingEntitlement));
        }

        let base_403 = spawn_mock_auth_server(true, 403, None).await;
        if let Ok(auth) = MicrosoftAuthenticator::new(mock_config(&base_403)) {
            let res = auth
                .complete_minecraft_chain(&SecretString::new("ms_tok"))
                .await;
            assert_eq!(res.err(), Some(AuthError::AppApprovalPending));
        }

        let base_no_xbox = spawn_mock_auth_server(true, 200, Some(2148916233)).await;
        if let Ok(auth) = MicrosoftAuthenticator::new(mock_config(&base_no_xbox)) {
            let res = auth
                .complete_minecraft_chain(&SecretString::new("ms_tok"))
                .await;
            assert_eq!(res.err(), Some(AuthError::MissingXboxProfile));
        }

        let base_child = spawn_mock_auth_server(true, 200, Some(2148916238)).await;
        if let Ok(auth) = MicrosoftAuthenticator::new(mock_config(&base_child)) {
            let res = auth
                .complete_minecraft_chain(&SecretString::new("ms_tok"))
                .await;
            assert_eq!(res.err(), Some(AuthError::ChildAccountNoFamily));
        }
    }
}
