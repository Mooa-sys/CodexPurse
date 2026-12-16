//! Read current-user Windows manual proxy settings for each quota request.
//! Never changes system settings or logs proxy addresses/credentials.
use crate::{diagnose, poller::PollError};
use windows::Win32::{
    Foundation::{GlobalFree, HGLOBAL},
    Networking::WinHttp::{
        WinHttpGetIEProxyConfigForCurrentUser, WINHTTP_CURRENT_USER_IE_PROXY_CONFIG,
    },
};

const PROXY_ENV: [&str; 6] = [
    "ALL_PROXY",
    "all_proxy",
    "HTTPS_PROXY",
    "https_proxy",
    "HTTP_PROXY",
    "http_proxy",
];

#[derive(Default)]
struct SystemProxy {
    server: String,
    bypass: String,
    automatic: bool,
}

fn current_user() -> Option<SystemProxy> {
    unsafe {
        let mut raw = WINHTTP_CURRENT_USER_IE_PROXY_CONFIG::default();
        let result = WinHttpGetIEProxyConfigForCurrentUser(&mut raw);
        let read = |s: windows::core::PWSTR| {
            if s.is_null() {
                String::new()
            } else {
                s.to_string().unwrap_or_default()
            }
        };
        let config = SystemProxy {
            server: read(raw.lpszProxy),
            bypass: read(raw.lpszProxyBypass),
            automatic: raw.fAutoDetect.as_bool() || !raw.lpszAutoConfigUrl.is_null(),
        };
        for s in [raw.lpszProxy, raw.lpszProxyBypass, raw.lpszAutoConfigUrl] {
            if !s.is_null() {
                let _ = GlobalFree(HGLOBAL(s.0.cast()));
            }
        }
        result.ok().map(|_| config)
    }
}

fn wildcard(pattern: &str, value: &str) -> bool {
    let (p, v) = (pattern.as_bytes(), value.as_bytes());
    let (mut i, mut j, mut star, mut retry) = (0, 0, None, 0);
    while j < v.len() {
        if i < p.len() && (p[i] == b'?' || p[i] == v[j]) {
            i += 1;
            j += 1;
        } else if i < p.len() && p[i] == b'*' {
            star = Some(i);
            i += 1;
            retry = j;
        } else if let Some(s) = star {
            retry += 1;
            j = retry;
            i = s + 1;
        } else {
            return false;
        }
    }
    while i < p.len() && p[i] == b'*' {
        i += 1;
    }
    i == p.len()
}

fn bypasses(list: &str, host: &str, port: &str, env: bool) -> bool {
    let host = host.to_ascii_lowercase();
    let authority = format!("{host}:{port}");
    list.split([';', ',', ' '])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .any(|rule| {
            let rule = rule.to_ascii_lowercase();
            if rule == "<local>" {
                return !host.contains('.') && !host.contains(':');
            }
            if env && !rule.contains(['*', '?', ':']) {
                let domain = rule.trim_start_matches('.');
                return host == domain || host.ends_with(&format!(".{domain}"));
            }
            wildcard(&rule, &host) || wildcard(&rule, &authority)
        })
}

fn select_server(settings: &str, scheme: &str) -> Option<String> {
    let mut fallback = None;
    for entry in settings
        .split([';', ' '])
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if let Some((protocol, address)) = entry.split_once('=') {
            if protocol.eq_ignore_ascii_case(scheme) {
                return Some(address.to_owned());
            }
        } else if fallback.is_none() {
            fallback = Some(entry.to_owned());
        }
    }
    fallback
}

pub fn configure(builder: ureq::AgentBuilder, url: &str) -> Result<ureq::AgentBuilder, PollError> {
    let (scheme, rest) = url.split_once("://").ok_or(PollError::RequestFailed)?;
    let authority = rest.split('/').next().unwrap_or_default();
    let (host, port) = authority
        .rsplit_once(':')
        .unwrap_or((authority, if scheme == "https" { "443" } else { "80" }));
    let no_proxy = std::env::var("NO_PROXY")
        .or_else(|_| std::env::var("no_proxy"))
        .unwrap_or_default();
    if bypasses(&no_proxy, host, port, true) {
        diagnose::log("quota proxy_source=environment_bypass");
        return Ok(builder.try_proxy_from_env(false));
    }
    if PROXY_ENV
        .iter()
        .any(|name| std::env::var(name).is_ok_and(|v| !v.trim().is_empty()))
    {
        diagnose::log("quota proxy_source=environment");
        return Ok(builder);
    }
    let builder = builder.try_proxy_from_env(false);
    let Some(config) = current_user() else {
        diagnose::log("quota proxy_source=direct system_config_unavailable");
        return Ok(builder);
    };
    if bypasses(&config.bypass, host, port, false) {
        diagnose::log("quota proxy_source=system_bypass");
        return Ok(builder);
    }
    if let Some(server) = select_server(&config.server, scheme) {
        let proxy = ureq::Proxy::new(server).map_err(|_| PollError::RequestFailed)?;
        diagnose::log("quota proxy_source=windows_manual");
        return Ok(builder.proxy(proxy));
    }
    diagnose::log(if config.automatic {
        "quota proxy_source=direct automatic_proxy_unsupported"
    } else {
        "quota proxy_source=direct"
    });
    Ok(builder)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_protocol_mapping_does_not_use_http_proxy_for_https() {
        assert_eq!(
            select_server("http=one:80;https=two:81", "https"),
            Some("two:81".into())
        );
        assert_eq!(select_server("http=one:80", "https"), None);
        assert_eq!(
            select_server("127.0.0.1:7890", "https"),
            Some("127.0.0.1:7890".into())
        );
        assert_eq!(select_server("", "https"), None);
    }
    #[test]
    fn bypass_rules_respect_domain_boundaries_and_local_hosts() {
        assert!(bypasses(
            "<local>;*.example.com",
            "api.example.com",
            "443",
            false
        ));
        assert!(bypasses("<local>", "intranet", "80", false));
        assert!(!bypasses("<local>", "chatgpt.com", "443", false));
        assert!(!bypasses(
            "*.example.com",
            "example.com.evil.test",
            "443",
            false
        ));
        assert!(bypasses(".example.com", "api.example.com", "443", true));
        assert!(!bypasses("example.com", "notexample.com", "443", true));
        assert!(bypasses("chatgpt.com:443", "CHATGPT.COM", "443", false));
        assert!(!bypasses("chatgpt.com:80", "chatgpt.com", "443", false));
        assert!(bypasses("*", "chatgpt.com", "443", true));
    }
}
