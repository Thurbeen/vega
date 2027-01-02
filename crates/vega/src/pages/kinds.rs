const UNKNOWN: &str = "text/plain; charset=utf-8";

fn extension(name: &str) -> String {
    name.rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .unwrap_or_default()
}

pub(super) fn picture_kind(name: &str) -> Option<&'static str> {
    Some(match extension(name).as_str() {
        "png" | "apng" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "svg" => "image/svg+xml",
        _ => return None,
    })
}

pub(super) fn is_model(name: &str) -> bool {
    extension(name) == "glb"
}

pub(super) fn shown_by(name: &str) -> Option<&'static str> {
    let kind = kind(name);
    if extension(name) == "svg" {
        return None;
    }
    [("video/", "video"), ("audio/", "audio"), ("image/", "img")]
        .into_iter()
        .find_map(|(family, tag)| kind.starts_with(family).then_some(tag))
}

pub(super) fn is_loaded_by_a_page(name: &str) -> bool {
    const FAMILIES: [&str; 5] = ["image/", "video/", "audio/", "font/", "model/"];
    const SINGLE: [&str; 5] = ["css", "js", "mjs", "vtt", "webmanifest"];
    let kind = kind(name);
    FAMILIES.iter().any(|family| kind.starts_with(family))
        || SINGLE.contains(&extension(name).as_str())
}

pub(super) fn is_html(name: &str) -> bool {
    matches!(extension(name).as_str(), "html" | "htm")
}

pub(crate) fn is_unknown(name: &str) -> bool {
    extension(name) != "txt" && kind(name) == UNKNOWN
}

pub(super) fn kind(name: &str) -> &'static str {
    if let Some(picture) = picture_kind(name) {
        return picture;
    }
    match extension(name).as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" | "map" => "application/json",
        "webmanifest" => "application/manifest+json",
        "vtt" => "text/vtt; charset=utf-8",
        "wasm" => "application/wasm",
        "pdf" => "application/pdf",
        "glb" => "model/gltf-binary",
        "gltf" => "model/gltf+json",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "ogv" => "video/ogg",
        "mov" => "video/quicktime",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "aac" => "audio/aac",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "bin" | "data" | "fbx" | "hdr" | "exr" | "ktx2" | "stl" | "splat" | "zip" => {
            "application/octet-stream"
        }
        _ => UNKNOWN,
    }
}
