use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr},
    time::{Duration, Instant, SystemTime},
};

use reqwest::{
    header::{HeaderMap, AGE, CACHE_CONTROL, DATE, EXPIRES, VARY},
    redirect::Policy,
    StatusCode,
};
use url::{Host, Url};

const FETCH_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_DOCUMENT_BYTES: usize = 16 * 1024;
const MAX_CACHE_AGE: Duration = Duration::from_secs(3600);

pub struct MetadataResponse {
    pub body: Vec<u8>,
    pub fresh_until: Instant,
}

pub async fn fetch(url: Url) -> Option<MetadataResponse> {
    tokio::time::timeout(FETCH_TIMEOUT, fetch_document(url))
        .await
        .ok()
        .flatten()
}

async fn fetch_document(url: Url) -> Option<MetadataResponse> {
    let port = url.port_or_known_default()?;
    let mut builder = reqwest::Client::builder()
        .https_only(true)
        .no_proxy()
        .redirect(Policy::none());
    match url.host()? {
        Host::Domain(host) => {
            let addresses: Vec<SocketAddr> =
                tokio::net::lookup_host((host, port)).await.ok()?.collect();
            if addresses.is_empty() || addresses.iter().any(|addr| !public_ip(addr.ip())) {
                return None;
            }
            builder = builder.resolve_to_addrs(host, &addresses);
        }
        Host::Ipv4(ip) if public_ip(ip.into()) => {}
        Host::Ipv6(ip) if public_ip(ip.into()) => {}
        _ => return None,
    }

    let sent = Instant::now();
    let mut response = builder.build().ok()?.get(url).send().await.ok()?;
    if response.status() != StatusCode::OK
        || response
            .content_length()
            .is_some_and(|len| len > MAX_DOCUMENT_BYTES as u64)
    {
        return None;
    }
    let fresh_until = sent + freshness(response.headers(), SystemTime::now());
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if chunk.len() > MAX_DOCUMENT_BYTES - body.len() {
            return None;
        }
        body.extend_from_slice(&chunk);
    }
    Some(MetadataResponse { body, fresh_until })
}

fn public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => public_ipv4(ip),
        IpAddr::V6(ip) => {
            let [first, second, ..] = ip.segments();
            // Only global unicast, excluding IETF assignments, documentation and 6to4.
            (0x2000..=0x3fff).contains(&first)
                && !(first == 0x2001 && (second < 0x0200 || second == 0x0db8))
                && first != 0x2002
                && !(first == 0x3fff && second < 0x1000)
        }
    }
}

fn public_ipv4(ip: Ipv4Addr) -> bool {
    !matches!(
        ip.octets(),
        [0 | 10 | 127 | 224..=255, ..]
            | [100, 64..=127, ..]
            | [169, 254, ..]
            | [172, 16..=31, ..]
            | [192, 0, 0 | 2, _]
            | [192, 88, 99, _]
            | [192, 168, ..]
            | [198, 18 | 19, ..]
            | [198, 51, 100, _]
            | [203, 0, 113, _]
    )
}

fn freshness(headers: &HeaderMap, now: SystemTime) -> Duration {
    if headers.contains_key(VARY) {
        return Duration::ZERO;
    }
    let mut max_age = None;
    let mut shared_max_age = None;
    for value in headers.get_all(CACHE_CONTROL) {
        let Ok(value) = value.to_str() else {
            return Duration::ZERO;
        };
        for directive in value.split(',') {
            let (name, value) = directive
                .trim()
                .split_once('=')
                .unwrap_or((directive.trim(), ""));
            let age = match name.trim().to_ascii_lowercase().as_str() {
                "no-store" | "no-cache" | "private" => return Duration::ZERO,
                "max-age" => &mut max_age,
                "s-maxage" => &mut shared_max_age,
                _ => continue,
            };
            if age.is_some() {
                return Duration::ZERO;
            }
            let Ok(seconds) = value.trim().trim_matches('"').parse::<u64>() else {
                return Duration::ZERO;
            };
            *age = Some(Duration::from_secs(seconds));
        }
    }

    let date = |key| httpdate::parse_http_date(headers.get(key)?.to_str().ok()?).ok();
    let origin_time = date(DATE).unwrap_or(now);
    let apparent_age = now.duration_since(origin_time).unwrap_or_default();
    let age = match headers.get(AGE) {
        Some(value) => match value
            .to_str()
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
        {
            Some(seconds) => Duration::from_secs(seconds),
            None => return Duration::ZERO,
        },
        None => Duration::ZERO,
    };
    shared_max_age
        .or(max_age)
        .or_else(|| date(EXPIRES)?.duration_since(origin_time).ok())
        .unwrap_or_default()
        .saturating_sub(apparent_age.max(age))
        .min(MAX_CACHE_AGE)
}

#[cfg(test)]
mod tests {
    use reqwest::header::HeaderValue;

    use super::*;

    #[tokio::test]
    async fn metadata_fetch_does_not_connect_to_loopback() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = Url::parse(&format!(
            "https://{}/metadata.json",
            listener.local_addr().unwrap()
        ))
        .unwrap();
        tokio::select! {
            biased;
            connection = listener.accept() => panic!("unexpected connection: {connection:?}"),
            result = fetch(url) => assert!(result.is_none()),
        }
    }

    #[test]
    fn address_policy_accepts_only_public_destinations() {
        for address in ["127.0.0.1", "10.0.0.1", "::1", "fc00::1"] {
            assert!(!public_ip(address.parse().unwrap()), "{address}");
        }
        for address in ["8.8.8.8", "2606:4700:4700::1111"] {
            assert!(public_ip(address.parse().unwrap()), "{address}");
        }
    }

    #[test]
    fn cache_expiry_accounts_for_response_age_and_cache_directives() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(60);
        let mut headers = HeaderMap::new();
        headers.insert(
            CACHE_CONTROL,
            HeaderValue::from_static("public, max-age=60"),
        );
        headers.insert(AGE, HeaderValue::from_static("15"));
        assert_eq!(freshness(&headers, now), Duration::from_secs(45));

        headers.append(CACHE_CONTROL, HeaderValue::from_static("NO-STORE"));
        assert_eq!(freshness(&headers, now), Duration::ZERO);

        headers.remove(CACHE_CONTROL);
        headers.insert(
            EXPIRES,
            HeaderValue::from_static("Thu, 01 Jan 1970 00:02:00 GMT"),
        );
        assert_eq!(freshness(&headers, now), Duration::from_secs(45));
    }
}
