//! Content Security Policy and navigation rules for the app's webview.
//!
//! The policy itself lives in `tauri.conf.json` (`app.security.csp`), where Tauri adds a per-load
//! nonce for the app's own `<style>` carrier (CodeMirror's style sheet) when it serves
//! `index.html`. The only runtime addition is the loopback media server's exact origin
//! (`http://127.0.0.1:<port>`): its port is picked when Studio starts, so it cannot be written in
//! the file, and allowing every loopback port instead would let the page reach any local service.
//!
//! The policy does not govern top-level navigation, so `is_app_url` decides which URLs the main
//! window may navigate to (only the app itself), and new windows (`window.open`) are refused.

use tauri::Url;
use tauri::utils::config::{Config, Csp, CspDirectiveSources};

/// Directives that receive the media server's origin.
const MEDIA_DIRECTIVES: [&str; 2] = ["img-src", "media-src"];

/// Adds the media server's origin to `img-src` and `media-src` (dropping their `'none'`
/// placeholder). Without an origin (the server did not start) the policy stays as configured,
/// so media from any server stays blocked.
pub fn apply(config: &mut Config, media_origin: Option<&str>) {
    let Some(origin) = media_origin else {
        return;
    };
    let Some(csp) = config.app.security.csp.take() else {
        return;
    };
    let mut map: std::collections::HashMap<String, CspDirectiveSources> = csp.into();
    for directive in MEDIA_DIRECTIVES {
        let sources: Vec<String> = map.remove(directive).unwrap_or_default().into();
        let mut sources: Vec<String> = sources
            .into_iter()
            .filter(|s| !s.is_empty() && s != "'none'")
            .collect();
        sources.push(origin.to_string());
        map.insert(directive.to_string(), CspDirectiveSources::List(sources));
    }
    config.app.security.csp = Some(Csp::DirectiveMap(map));
}

/// Whether the main window may navigate to `url`: the app's own pages only (`tauri://localhost`
/// on Linux and macOS, `http(s)://tauri.localhost` on Windows), plus the Vite dev server when
/// running `tauri dev`. Everything else (links, `location.href = ...`, form posts) is refused;
/// external pages are opened by Rust commands through the system's opener instead.
pub fn is_app_url(url: &Url, dev_url: Option<&Url>) -> bool {
    let host = url.host_str();
    match url.scheme() {
        "tauri" => host == Some("localhost"),
        "http" | "https" if host == Some("tauri.localhost") => true,
        _ => dev_url.is_some_and(|d| d.origin() == url.origin()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn configured() -> Config {
        serde_json::from_str(include_str!("../../tauri.conf.json")).unwrap()
    }

    fn directives(config: &Config) -> HashMap<String, Vec<String>> {
        let csp = config
            .app
            .security
            .csp
            .clone()
            .expect("a CSP is configured");
        let map: HashMap<String, CspDirectiveSources> = csp.into();
        map.into_iter().map(|(k, v)| (k, v.into())).collect()
    }

    fn sources<'a>(d: &'a HashMap<String, Vec<String>>, name: &str) -> &'a [String] {
        d.get(name)
            .unwrap_or_else(|| panic!("{name} is missing"))
            .as_slice()
    }

    const ORIGIN: &str = "http://127.0.0.1:43123";

    /// Rules the policy must keep, before and after the media origin is added.
    fn assert_restrictive(d: &HashMap<String, Vec<String>>) {
        for (name, list) in d {
            for s in list {
                assert!(
                    !matches!(
                        s.as_str(),
                        "'unsafe-eval'"
                            | "'unsafe-inline'"
                            | "'unsafe-hashes'"
                            | "'wasm-unsafe-eval'"
                            | "*"
                            | "http:"
                            | "https:"
                            | "ws:"
                            | "wss:"
                            | "blob:"
                            | "filesystem:"
                    ),
                    "{name} must not allow {s}"
                );
                assert!(!s.contains('*'), "{name} must not use a wildcard: {s}");
                if s == "data:" {
                    assert_eq!(name, "img-src", "data: URLs are for images only");
                }
            }
        }
        for name in [
            "default-src",
            "object-src",
            "base-uri",
            "form-action",
            "frame-src",
            "frame-ancestors",
            "worker-src",
            "manifest-src",
        ] {
            assert_eq!(sources(d, name), ["'none'"], "{name}");
        }
        assert_eq!(sources(d, "script-src"), ["'self'"]);
        assert_eq!(sources(d, "style-src"), ["'self'"]);
        assert_eq!(sources(d, "font-src"), ["'self'"]);
        assert_eq!(
            sources(d, "connect-src"),
            ["ipc:", "http://ipc.localhost"],
            "only Tauri IPC; the media server is not reachable by fetch"
        );
    }

    #[test]
    fn the_configured_policy_is_restrictive_and_allows_no_media_server_yet() {
        let config = configured();
        let d = directives(&config);
        assert_restrictive(&d);
        assert_eq!(sources(&d, "img-src"), ["'self'", "data:"]);
        assert_eq!(sources(&d, "media-src"), ["'none'"]);
    }

    #[test]
    fn the_runtime_policy_allows_exactly_the_media_server() {
        let mut config = configured();
        apply(&mut config, Some(ORIGIN));
        let d = directives(&config);
        assert_restrictive(&d);
        assert_eq!(sources(&d, "img-src"), ["'self'", "data:", ORIGIN]);
        assert_eq!(sources(&d, "media-src"), [ORIGIN]);
        // Applying is the only change: everything else is as configured.
        let before = directives(&configured());
        for (name, list) in &before {
            if !MEDIA_DIRECTIVES.contains(&name.as_str()) {
                assert_eq!(&d[name], list, "{name}");
            }
        }
        assert_eq!(d.len(), before.len());
    }

    #[test]
    fn without_a_media_server_the_policy_is_unchanged() {
        let mut config = configured();
        apply(&mut config, None);
        assert_eq!(directives(&config), directives(&configured()));
    }

    #[test]
    fn the_media_server_origin_matches_its_urls() {
        let server = crate::services::media_server::MediaServer::start();
        let origin = server.origin().unwrap();
        assert!(origin.starts_with("http://127.0.0.1:"));
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("a.mp4");
        std::fs::write(&f, b"x").unwrap();
        let url = server.url_for(&f).unwrap();
        assert!(url.starts_with(&format!("{origin}/media/")), "{url}");
    }

    #[test]
    fn the_main_window_is_created_by_studio_with_its_navigation_rules() {
        let config = configured();
        let main = config
            .app
            .windows
            .iter()
            .find(|w| w.label == "main")
            .unwrap();
        assert!(
            !main.create,
            "lib.rs builds the window so it can attach on_navigation and on_new_window"
        );
    }

    #[test]
    fn only_the_app_itself_may_be_navigated_to() {
        let u = |s: &str| Url::parse(s).unwrap();
        for ok in [
            "tauri://localhost/",
            "tauri://localhost/projects/1/assets",
            "http://tauri.localhost/index.html",
            "https://tauri.localhost/",
        ] {
            assert!(is_app_url(&u(ok), None), "{ok}");
        }
        for bad in [
            "https://example.com/",
            "http://localhost:1420/",
            "http://127.0.0.1:43123/media/00",
            "tauri://evil/",
            "http://tauri.localhost.evil.com/",
            "file:///etc/passwd",
            "about:blank",
            "data:text/html,hi",
            "javascript:alert(1)",
        ] {
            assert!(!is_app_url(&u(bad), None), "{bad}");
        }
        let dev = u("http://localhost:1420");
        assert!(is_app_url(&u("http://localhost:1420/projects"), Some(&dev)));
        assert!(!is_app_url(&u("http://localhost:1421/"), Some(&dev)));
    }
}
