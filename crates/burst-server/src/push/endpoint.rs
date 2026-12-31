//! Which push endpoints Burst sends to (ADR-019). A member chooses the
//! endpoint, so only the hosts the operator lists are reachable.

use std::net::IpAddr;

/// The longest endpoint accepted. Push services issue a few hundred characters.
pub const MAX_ENDPOINT_LEN: usize = 2048;

/// `endpoint` parsed, when it is HTTPS to a host in `hosts` (the host itself
/// or a subdomain of it), or HTTP to a listed loopback address.
pub fn permitted(endpoint: &str, hosts: &[String]) -> Option<reqwest::Url> {
    if endpoint.len() > MAX_ENDPOINT_LEN {
        return None;
    }
    let url = reqwest::Url::parse(endpoint).ok()?;
    if !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    let host = url
        .host_str()?
        .trim_start_matches('[')
        .trim_end_matches(']');
    let host = host.to_ascii_lowercase();
    let ip = host.parse::<IpAddr>().ok();
    match url.scheme() {
        "https" => {}
        "http" if ip.is_some_and(|ip| ip.is_loopback()) => {}
        _ => return None,
    }
    let listed = hosts.iter().any(|entry| {
        let entry = entry.trim_start_matches('[').trim_end_matches(']');
        match ip {
            // An address matches only itself.
            Some(ip) => entry.parse::<IpAddr>().is_ok_and(|e| e == ip),
            None => {
                host == *entry
                    || host
                        .strip_suffix(entry)
                        .is_some_and(|prefix| prefix.ends_with('.'))
            }
        }
    });
    listed.then_some(url)
}

/// `origin`, when it is the origin of an HTTPS address or of HTTP to a
/// loopback address: the contact for an instance with no `push.contact`.
pub fn instance_origin(origin: &str) -> Option<String> {
    let url = reqwest::Url::parse(origin).ok()?;
    let serialized = url.origin().ascii_serialization();
    // Nothing beyond the origin: no path, query, fragment or credentials.
    if serialized != origin.trim_end_matches('/') {
        return None;
    }
    let host = url
        .host_str()?
        .trim_start_matches('[')
        .trim_end_matches(']');
    let loopback = host == "localhost" || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback());
    match url.scheme() {
        "https" => Some(serialized),
        "http" if loopback => Some(serialized),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn defaults() -> Vec<String> {
        crate::config::PushConfig::default().endpoint_hosts
    }

    #[test]
    fn the_browser_vendors_push_services_are_reachable() {
        for endpoint in [
            "https://fcm.googleapis.com/fcm/send/dGVzdA:APA91b",
            "https://updates.push.services.mozilla.com/wpush/v2/gAAAAA",
            "https://web.push.apple.com/QGuQyavXutnMH",
            "https://wns2-par02p.notify.windows.com/w/?token=BQYAAA",
        ] {
            assert!(permitted(endpoint, &defaults()).is_some(), "{endpoint}");
        }
    }

    #[test]
    fn no_other_host_is_reachable() {
        for endpoint in [
            "https://example.com/push",
            "https://evilfcm.googleapis.com.example.com/x",
            "https://notfcm.googleapis.com/x",
            "https://googleapis.com/x",
            "https://169.254.169.254/latest/meta-data",
            "https://127.0.0.1:3001/metrics",
            "https://localhost/x",
        ] {
            assert!(permitted(endpoint, &defaults()).is_none(), "{endpoint}");
        }
    }

    #[test]
    fn plain_http_is_refused_except_to_a_listed_loopback_address() {
        assert!(permitted("http://fcm.googleapis.com/fcm/send/x", &defaults()).is_none());
        assert!(permitted("http://127.0.0.1:4100/push", &defaults()).is_none());
        let hosts = vec!["127.0.0.1".to_string(), "::1".to_string()];
        assert!(permitted("http://127.0.0.1:4100/push", &hosts).is_some());
        assert!(permitted("http://[::1]:4100/push", &hosts).is_some());
        assert!(permitted("http://127.0.0.2:4100/push", &hosts).is_none());
        let named = vec!["push.internal".to_string()];
        assert!(permitted("http://push.internal/x", &named).is_none());
        assert!(permitted("https://push.internal/x", &named).is_some());
    }

    #[test]
    fn credentials_other_schemes_and_long_endpoints_are_refused() {
        for endpoint in [
            "https://user:pass@fcm.googleapis.com/fcm/send/x",
            "ftp://fcm.googleapis.com/x",
            "fcm.googleapis.com/x",
            "",
        ] {
            assert!(permitted(endpoint, &defaults()).is_none(), "{endpoint}");
        }
        let long = format!(
            "https://fcm.googleapis.com/{}",
            "a".repeat(MAX_ENDPOINT_LEN)
        );
        assert!(permitted(&long, &defaults()).is_none());
    }

    #[test]
    fn host_names_match_whatever_their_case() {
        assert!(permitted("https://FCM.GoogleAPIs.com/fcm/send/x", &defaults()).is_some());
    }

    #[test]
    fn an_instance_origin_is_an_https_origin_or_a_local_one() {
        assert_eq!(
            instance_origin("https://chat.example.com").as_deref(),
            Some("https://chat.example.com")
        );
        assert_eq!(
            instance_origin("https://chat.example.com:8443/").as_deref(),
            Some("https://chat.example.com:8443")
        );
        assert_eq!(
            instance_origin("http://localhost:5173").as_deref(),
            Some("http://localhost:5173")
        );
        for bad in [
            "http://chat.example.com",
            "https://chat.example.com/path",
            "https://chat.example.com?x=1",
            "mailto:ops@example.com",
            "chat.example.com",
        ] {
            assert_eq!(instance_origin(bad), None, "{bad}");
        }
    }
}
