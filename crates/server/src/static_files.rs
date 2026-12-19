use axum::{
    http::{HeaderMap, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use rust_embed::RustEmbed;
use std::io::Read;

const INDEX: &str = "index.html";
const HASHED_DIR: &str = "assets/";
const API_PREFIX: &str = "api/";
const BROTLI_EXT: &str = ".br";
const IMMUTABLE: &str = "public, max-age=31536000, immutable";

/// The built frontend. Run the web build first; a missing folder only means
/// nothing is served.
#[derive(RustEmbed)]
#[folder = "../../web/dist"]
#[allow_missing = true]
struct Frontend;

/// Serves embedded files, falling back to the SPA entry for client routes.
pub async fn serve(uri: Uri, headers: HeaderMap) -> Response {
    let path = uri.path().trim_start_matches('/');
    if path.starts_with(API_PREFIX) {
        return StatusCode::NOT_FOUND.into_response();
    }

    // Hashed files are only embedded brotli-compressed. Browsers advertise
    // brotli only over HTTPS or localhost, so other clients get it decoded.
    if path.starts_with(HASHED_DIR)
        && let Some(file) = Frontend::get(&format!("{path}{BROTLI_EXT}"))
    {
        let content_type = mime_guess::from_path(path)
            .first_or_octet_stream()
            .to_string();
        let common = [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, IMMUTABLE.to_string()),
            (header::VARY, "Accept-Encoding".to_string()),
        ];
        if accepts_brotli(&headers) {
            return (common, [(header::CONTENT_ENCODING, "br")], file.data).into_response();
        }
        let mut plain = Vec::new();
        if brotli_decompressor::Decompressor::new(file.data.as_ref(), 4096)
            .read_to_end(&mut plain)
            .is_err()
        {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
        return (common, plain).into_response();
    }

    let (file, name) = match Frontend::get(path) {
        Some(file) if !path.is_empty() => (file, path),
        _ => match Frontend::get(INDEX) {
            Some(file) => (file, INDEX),
            None => return StatusCode::NOT_FOUND.into_response(),
        },
    };

    // Files under the hashed directory change name when their content does.
    let cache = if name.starts_with(HASHED_DIR) {
        IMMUTABLE
    } else {
        "no-cache"
    };
    (
        [
            (header::CONTENT_TYPE, file.metadata.mimetype().to_string()),
            (header::CACHE_CONTROL, cache.to_string()),
        ],
        file.data,
    )
        .into_response()
}

fn accepts_brotli(headers: &HeaderMap) -> bool {
    headers
        .get_all(header::ACCEPT_ENCODING)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .any(|enc| enc.split(';').next().is_some_and(|n| n.trim() == "br"))
}
