//! The explorer and detailed Atlas as one HTML file for offline use (E6.5):
//! the viewer's standalone script and styles inline, the bundle as JSON.
//!
//! The viewer is built by `npm run build` in `viewer/` and committed under
//! `viewer/dist/`, so building `rosetta` needs no Node.

/// The viewer's standalone script.
pub const STANDALONE_JS: &str = include_str!("../../../viewer/dist/standalone.js");
/// The viewer's styles.
pub const APP_CSS: &str = concat!(
    include_str!("../../../viewer/dist/app.css"),
    include_str!("../../../viewer/dist/atlas-fonts.css")
);

/// Escape for an HTML text node.
fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Make text safe inside a `<script>` element: no `</script`, no `<!--`.
/// JSON stays valid because `\/` is an escaped `/`.
pub fn script_safe(s: &str) -> String {
    s.replace("</", "<\\/").replace("<!--", "\\u003c!--")
}

/// A single-file page showing `bundle_json` (a serialised bundle).
pub fn export(bundle_json: &str, title: &str) -> String {
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<meta name=\"generator\" content=\"rosetta\">\n<title>{} · atlas</title>\n<style>{}</style>\n</head>\n<body>\n<div id=\"app\"></div>\n<script type=\"application/json\" id=\"rosetta-bundle\">{}</script>\n<script>{}</script>\n</body>\n</html>\n",
        esc(title),
        APP_CSS,
        script_safe(bundle_json),
        script_safe(STANDALONE_JS),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_cannot_close_the_script() {
        let page = export(r#"{"name":"</script><script>alert(1)</script>"}"#, "a<b");
        assert!(!page.contains("</script><script>alert"));
        assert!(page.contains("<title>a&lt;b · atlas</title>"));
        assert_eq!(page.matches("</script>").count(), 2);
    }

    #[test]
    fn comment_markers_in_source_excerpts_keep_valid_json() {
        let data = r#"{"excerpt":"<!-- archived -->"}"#;
        assert_eq!(script_safe(data), r#"{"excerpt":"\u003c!-- archived -->"}"#);
    }
}
