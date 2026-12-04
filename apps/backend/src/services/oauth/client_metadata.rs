use std::{collections::HashMap, sync::Mutex, time::Instant};

use serde::Deserialize;
use url::Url;

use super::{
    allowed_redirect, OAuthClient, AUTH_METHOD_NONE, MAX_CLIENT_NAME_LENGTH, MAX_REDIRECT_URIS,
    MAX_URI_LENGTH,
};
use crate::platform::client_metadata::fetch;

const MAX_CACHED_CLIENTS: usize = 256;

#[derive(Default)]
pub(super) struct MetadataClients {
    cache: Mutex<HashMap<String, (Instant, OAuthClient)>>,
}

#[derive(Deserialize)]
struct Document {
    client_id: String,
    client_name: String,
    redirect_uris: Vec<String>,
    token_endpoint_auth_method: Option<String>,
    #[serde(flatten)]
    extensions: HashMap<String, serde_json::Value>,
}

impl MetadataClients {
    pub(super) async fn get(&self, id: &str) -> Option<OAuthClient> {
        let url = metadata_url(id)?;
        {
            let mut cache = self.cache.lock().unwrap();
            let now = Instant::now();
            cache.retain(|_, (expiry, _)| *expiry > now);
            if let Some((_, client)) = cache.get(id) {
                return Some(client.clone());
            }
        }

        let response = fetch(url).await?;
        let client = parse_document(id, &response.body)?;
        if response.fresh_until > Instant::now() {
            let mut cache = self.cache.lock().unwrap();
            if cache.len() >= MAX_CACHED_CLIENTS {
                if let Some((oldest, _)) = cache.iter().min_by_key(|(_, (expiry, _))| *expiry) {
                    let oldest = oldest.clone();
                    cache.remove(&oldest);
                }
            }
            cache.insert(id.into(), (response.fresh_until, client.clone()));
        }
        Some(client)
    }
}

fn metadata_url(id: &str) -> Option<Url> {
    if id.len() > MAX_URI_LENGTH
        || id
            .bytes()
            .any(|byte| byte.is_ascii_control() || byte == b'\\' || byte == b' ')
    {
        return None;
    }
    let (authority, path) = id.split_once("://")?.1.split_once('/')?;
    let path = path.split(['?', '#']).next()?;
    let url = Url::parse(id).ok()?;
    (url.scheme() == "https"
        && !authority.contains(['@', '?', '#'])
        && url.fragment().is_none()
        && url.path().strip_prefix('/') == Some(path))
    .then_some(url)
}

fn parse_document(id: &str, body: &[u8]) -> Option<OAuthClient> {
    let document: Document = serde_json::from_slice(body).ok()?;
    let name = document.client_name.trim();
    if document.client_id != id
        || name.is_empty()
        || name.chars().count() > MAX_CLIENT_NAME_LENGTH
        || document.redirect_uris.is_empty()
        || document.redirect_uris.len() > MAX_REDIRECT_URIS
        || document
            .redirect_uris
            .iter()
            .any(|uri| allowed_redirect(uri).is_err())
        || document
            .token_endpoint_auth_method
            .as_deref()
            .is_some_and(|method| method != AUTH_METHOD_NONE)
        || document.extensions.contains_key("client_secret")
        || document.extensions.contains_key("client_secret_expires_at")
    {
        return None;
    }
    Some(OAuthClient {
        id: document.client_id,
        name: name.into(),
        redirect_uris: document.redirect_uris,
        auth_method: AUTH_METHOD_NONE.into(),
        secret_hash: None,
        created_at: chrono::Utc::now(),
    })
}

#[cfg(test)]
#[path = "../../../tests/common/mod.rs"]
mod test_support;

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const ID: &str = "https://client.example/oauth/metadata.json";

    #[tokio::test]
    async fn cached_metadata_client_can_authorize_and_exchange_a_code() {
        use super::super::{OAuth, TokenRequest};
        use super::test_support::{challenge, MemoryOAuthRepository, ORIGIN, VERIFIER};
        use crate::models::OAuthAuthorizationRequest;
        use std::time::Duration;

        const REDIRECT: &str = "http://127.0.0.1:8123/callback";
        let oauth = OAuth::new(MemoryOAuthRepository::default(), ORIGIN);
        let document = json!({
            "client_id": ID,
            "client_name": "MCP client",
            "redirect_uris": [REDIRECT]
        });
        let client = parse_document(ID, document.to_string().as_bytes()).unwrap();
        oauth.metadata_clients.cache.lock().unwrap().insert(
            ID.into(),
            (Instant::now() + Duration::from_secs(60), client),
        );
        let mut request = OAuthAuthorizationRequest {
            client_id: Some(ID.into()),
            redirect_uri: Some("http://127.0.0.1:8124/callback".into()),
            response_type: Some("code".into()),
            code_challenge: Some(challenge(VERIFIER)),
            code_challenge_method: Some("S256".into()),
            ..Default::default()
        };
        assert!(oauth.review(&request).await.is_err());
        request.redirect_uri = Some(REDIRECT.into());
        assert_eq!(
            oauth.review(&request).await.unwrap().client_name,
            "MCP client"
        );
        let redirect = oauth
            .decide(uuid::Uuid::new_v4(), &request, true)
            .await
            .unwrap();
        let code = Url::parse(&redirect)
            .unwrap()
            .query_pairs()
            .find_map(|(key, value)| (key == "code").then(|| value.into_owned()))
            .unwrap();
        let tokens = oauth
            .exchange(TokenRequest {
                grant_type: Some("authorization_code".into()),
                client_id: Some(ID.into()),
                redirect_uri: Some(REDIRECT.into()),
                code: Some(code),
                code_verifier: Some(VERIFIER.into()),
                ..Default::default()
            })
            .await
            .unwrap();
        assert!(oauth
            .authenticate(&tokens.access_token)
            .await
            .unwrap()
            .is_some());
    }

    #[test]
    fn metadata_urls_require_https_and_an_explicit_path() {
        assert!(metadata_url(ID).is_some());
        for id in [
            "http://client.example/metadata.json",
            "https://client.example",
            "https://client.example/metadata.json#fragment",
            "https://user@client.example/metadata.json",
            "https://client.example/oauth/%2e%2e/metadata.json",
        ] {
            assert!(metadata_url(id).is_none());
        }
    }

    #[test]
    fn metadata_must_identify_the_client_and_declare_safe_redirects() {
        let document = json!({
            "client_id": ID,
            "client_name": "MCP client",
            "redirect_uris": ["http://127.0.0.1:8123/callback"],
            "token_endpoint_auth_method": "none"
        });
        let parse = |value: &serde_json::Value| parse_document(ID, value.to_string().as_bytes());
        let client = parse(&document).unwrap();
        assert_eq!(client.name, "MCP client");
        assert_eq!(client.redirect_uris, ["http://127.0.0.1:8123/callback"]);
        for (field, value) in [
            ("client_id", json!("https://other.example/metadata.json")),
            ("client_name", json!(null)),
            ("redirect_uris", json!([])),
            ("redirect_uris", json!(["http://client.example/callback"])),
            ("token_endpoint_auth_method", json!("client_secret_basic")),
        ] {
            let mut invalid = document.clone();
            invalid[field] = value;
            assert!(parse(&invalid).is_none(), "{field}");
        }
    }
}
