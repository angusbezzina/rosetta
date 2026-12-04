//! Serves the dashboard built from `web/` (committed under `assets/`).
const APP: &str = include_str!("../assets/dashboard/app.js");

pub fn serve() {
    println!("serving {} bytes on http://127.0.0.1:4810", APP.len());
}
