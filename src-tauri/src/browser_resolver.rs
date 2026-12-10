//! Pure browser resolution hierarchy for link resources.
//!
//! Kept free of database, Tauri, and platform-specific types so every cell of
//! the resolution matrix can be tested deterministically on any host OS.

/// `app_settings` key storing the user's app-wide default browser preference.
pub const DEFAULT_BROWSER_SETTING_KEY: &str = "default_browser";

/// Whether a resolved named browser came from the resource itself or from the
/// global default browser setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserSource {
    Explicit,
    Global,
}

/// What the launcher should actually execute for a link resource.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrowserTarget {
    OsDefault,
    Named {
        browser: String,
        profile: Option<String>,
        source: BrowserSource,
    },
}

/// Complete decision produced by [`resolve_browser`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserResolution {
    pub target: BrowserTarget,
    /// True only when the resource followed the global default browser and
    /// that global browser is unavailable on this platform.
    pub fell_back_from_global: bool,
    /// The unavailable global browser id when `fell_back_from_global` is true.
    pub unavailable_global_browser: Option<String>,
}

/// Extracts the scheme prefix before `:` (e.g. `"https"` from
/// `"https://example.com"` or `"file"` from `"file:///C:/doc.pdf"`).
pub fn url_scheme(url: &str) -> &str {
    url.trim()
        .split_once(':')
        .map(|(scheme, _)| scheme)
        .unwrap_or("")
}

/// Resolves which browser (and optional profile) should open a link.
pub fn resolve_browser(
    resource_preferred_app: &str,
    profile_name: Option<&str>,
    url_scheme: &str,
    global_default_browser: Option<&str>,
    launchable_browsers: &[&str],
) -> BrowserResolution {
    let resource_pref = resource_preferred_app.trim().to_ascii_lowercase();
    let clean_profile = profile_name
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(String::from);
    let scheme = url_scheme.trim().to_ascii_lowercase();
    let is_web_scheme = scheme == "http" || scheme == "https";

    let can_launch = |browser: &str| {
        browser != "default"
            && browser != "system"
            && launchable_browsers
                .iter()
                .any(|candidate| candidate.eq_ignore_ascii_case(browser))
    };

    // 1. Explicit "system" on the resource always uses the OS default handler.
    if resource_pref == "system" {
        return BrowserResolution {
            target: BrowserTarget::OsDefault,
            fell_back_from_global: false,
            unavailable_global_browser: None,
        };
    }

    // 2. Resource set to "default" (or empty) follows the global default browser
    //    for web links (http/https) only; local file:// links stay on OS default.
    if resource_pref.is_empty() || resource_pref == "default" {
        if !is_web_scheme {
            return BrowserResolution {
                target: BrowserTarget::OsDefault,
                fell_back_from_global: false,
                unavailable_global_browser: None,
            };
        }

        let global_pref = global_default_browser
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_ascii_lowercase)
            .unwrap_or_else(|| "system".to_string());

        if global_pref == "system" || global_pref == "default" {
            return BrowserResolution {
                target: BrowserTarget::OsDefault,
                fell_back_from_global: false,
                unavailable_global_browser: None,
            };
        }

        if can_launch(&global_pref) {
            return BrowserResolution {
                target: BrowserTarget::Named {
                    browser: global_pref,
                    // Profiles apply only when an explicit browser is set on the resource.
                    profile: None,
                    source: BrowserSource::Global,
                },
                fell_back_from_global: false,
                unavailable_global_browser: None,
            };
        }

        return BrowserResolution {
            target: BrowserTarget::OsDefault,
            fell_back_from_global: true,
            unavailable_global_browser: Some(global_pref),
        };
    }

    // 3. Explicit named browser on the resource wins (including for file:// links).
    //    If unavailable on this platform (e.g. Safari on Windows), fall back
    //    gracefully to OS default without flagging a global-browser fallback.
    if can_launch(&resource_pref) {
        BrowserResolution {
            target: BrowserTarget::Named {
                browser: resource_pref,
                profile: clean_profile,
                source: BrowserSource::Explicit,
            },
            fell_back_from_global: false,
            unavailable_global_browser: None,
        }
    } else {
        BrowserResolution {
            target: BrowserTarget::OsDefault,
            fell_back_from_global: false,
            unavailable_global_browser: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIN_BROWSERS: &[&str] = &["default", "system", "chrome", "edge", "firefox"];
    const MAC_BROWSERS: &[&str] = &["default", "system", "safari", "chrome", "edge", "firefox"];

    #[test]
    fn explicit_resource_browser_wins_over_global_setting_for_web_and_file_links() {
        for scheme in ["http", "https", "file", "HTTPS"] {
            let res = resolve_browser(
                "firefox",
                Some("Work"),
                scheme,
                Some("chrome"),
                WIN_BROWSERS,
            );
            assert_eq!(
                res,
                BrowserResolution {
                    target: BrowserTarget::Named {
                        browser: "firefox".into(),
                        profile: Some("Work".into()),
                        source: BrowserSource::Explicit,
                    },
                    fell_back_from_global: false,
                    unavailable_global_browser: None,
                },
                "scheme={scheme}"
            );
        }
    }

    #[test]
    fn explicit_system_resource_always_uses_os_default_and_suppresses_profile() {
        for scheme in ["http", "https", "file"] {
            for global in [None, Some("system"), Some("chrome"), Some("safari")] {
                let res = resolve_browser(
                    "system",
                    Some("Profile 1"),
                    scheme,
                    global,
                    MAC_BROWSERS,
                );
                assert_eq!(
                    res,
                    BrowserResolution {
                        target: BrowserTarget::OsDefault,
                        fell_back_from_global: false,
                        unavailable_global_browser: None,
                    },
                    "scheme={scheme}, global={global:?}"
                );
            }
        }
    }

    #[test]
    fn default_resource_follows_global_setting_for_http_and_https_only() {
        // Unset or "system" global setting stays on OS default.
        for global in [None, Some(""), Some("  "), Some("system"), Some("default")] {
            let res = resolve_browser(
                "default",
                Some("Profile 1"),
                "https",
                global,
                WIN_BROWSERS,
            );
            assert_eq!(
                res,
                BrowserResolution {
                    target: BrowserTarget::OsDefault,
                    fell_back_from_global: false,
                    unavailable_global_browser: None,
                },
                "global={global:?}"
            );
        }

        // Launchable global browser applies to http and https with profile suppressed.
        for (browsers, global) in [
            (WIN_BROWSERS, "chrome"),
            (WIN_BROWSERS, "edge"),
            (WIN_BROWSERS, "firefox"),
            (MAC_BROWSERS, "safari"),
        ] {
            for scheme in ["http", "https"] {
                let res = resolve_browser(
                    "default",
                    Some("Profile 1"),
                    scheme,
                    Some(global),
                    browsers,
                );
                assert_eq!(
                    res,
                    BrowserResolution {
                        target: BrowserTarget::Named {
                            browser: global.into(),
                            profile: None,
                            source: BrowserSource::Global,
                        },
                        fell_back_from_global: false,
                        unavailable_global_browser: None,
                    },
                    "global={global}, scheme={scheme}"
                );
            }
        }
    }

    #[test]
    fn default_resource_file_links_always_use_os_handler_without_global_fallback_flag() {
        for global in [Some("chrome"), Some("safari"), Some("firefox")] {
            let res = resolve_browser(
                "default",
                Some("Profile 1"),
                "file",
                global,
                WIN_BROWSERS,
            );
            assert_eq!(
                res,
                BrowserResolution {
                    target: BrowserTarget::OsDefault,
                    fell_back_from_global: false,
                    unavailable_global_browser: None,
                },
                "global={global:?}"
            );
        }
    }

    #[test]
    fn unavailable_platform_browser_sets_fallback_flag_only_when_global_sourced() {
        // Explicit Safari on Windows falls back to OS default WITHOUT setting fallback flag.
        let explicit = resolve_browser(
            "safari",
            Some("Work"),
            "https",
            Some("chrome"),
            WIN_BROWSERS,
        );
        assert_eq!(
            explicit,
            BrowserResolution {
                target: BrowserTarget::OsDefault,
                fell_back_from_global: false,
                unavailable_global_browser: None,
            }
        );

        // Global Safari on Windows falls back to OS default AND sets fallback flag.
        let global = resolve_browser(
            "default",
            Some("Work"),
            "https",
            Some("safari"),
            WIN_BROWSERS,
        );
        assert_eq!(
            global,
            BrowserResolution {
                target: BrowserTarget::OsDefault,
                fell_back_from_global: true,
                unavailable_global_browser: Some("safari".into()),
            }
        );
    }

    #[test]
    fn blank_profiles_are_normalized_to_none_and_non_explicit_profiles_are_suppressed() {
        let blank_explicit = resolve_browser(
            "chrome",
            Some("   "),
            "https",
            Some("system"),
            WIN_BROWSERS,
        );
        assert_eq!(
            blank_explicit.target,
            BrowserTarget::Named {
                browser: "chrome".into(),
                profile: None,
                source: BrowserSource::Explicit,
            }
        );

        let global_sourced = resolve_browser(
            "default",
            Some("Profile 2"),
            "https",
            Some("chrome"),
            WIN_BROWSERS,
        );
        assert_eq!(
            global_sourced.target,
            BrowserTarget::Named {
                browser: "chrome".into(),
                profile: None,
                source: BrowserSource::Global,
            }
        );
    }

    #[test]
    fn extracts_url_schemes_cleanly() {
        assert_eq!(url_scheme("https://example.com/path"), "https");
        assert_eq!(url_scheme("http://localhost:3000"), "http");
        assert_eq!(url_scheme("file:///C:/docs/spec.pdf"), "file");
        assert_eq!(url_scheme("  HTTPS://EXAMPLE.COM "), "HTTPS");
        assert_eq!(url_scheme("no-scheme"), "");
    }
}
