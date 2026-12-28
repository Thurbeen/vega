#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const CURL: &str = r#"#!/bin/sh
while [ $# -gt 1 ]; do
  [ "$1" = --output ] && out=$2
  shift
done
echo "$1" >> "$CDN/asked"
name=$(printf %s "$1" | tr -c 'A-Za-z0-9.\n' _)
[ -f "$CDN/$name" ] || { echo "curl: (22) The requested URL returned error: 404" >&2; exit 22; }
tail -n +3 "$CDN/$name" > "$out"
head -n 2 "$CDN/$name"
"#;

struct Cdn {
    dir: tempfile::TempDir,
}

impl Cdn {
    fn new(served: &[(&str, &str, &str)]) -> Self {
        let cdn = Self {
            dir: tempfile::tempdir().expect("a folder"),
        };
        let curl = cdn.at("bin/curl");
        fs::create_dir_all(curl.parent().expect("a folder")).expect("a folder");
        fs::write(&curl, CURL).expect("a stand-in");
        fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).expect("it runs");
        for (url, kind, body) in served {
            cdn.serves(url, url, kind, body);
        }
        cdn
    }

    fn at(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn serves(&self, url: &str, lands: &str, kind: &str, body: &str) {
        let plain = |c: char| c.is_ascii_alphanumeric() || c == '.';
        let name = url.replace(|c| !plain(c), "_");
        fs::write(self.at(&name), format!("{kind}\n{lands}\n{body}")).expect("a file");
    }

    fn page(&self, files: &[(&str, &str)]) -> PathBuf {
        let page = self.at("page");
        for (name, text) in files {
            let file = page.join(name);
            fs::create_dir_all(file.parent().expect("a folder")).expect("a folder");
            fs::write(file, text).expect("a file");
        }
        page
    }

    fn pack(&self, page: &Path) -> Output {
        let path = std::env::var("PATH").expect("a PATH");
        Command::new(env!("CARGO_BIN_EXE_vega"))
            .args(["page", "pack"])
            .arg(page)
            .env("CDN", self.dir.path())
            .env("PATH", format!("{}:{path}", self.at("bin").display()))
            .output()
            .expect("vega runs")
    }

    fn asked(&self) -> Vec<String> {
        let asked = fs::read_to_string(self.at("asked")).unwrap_or_default();
        let mut asked: Vec<String> = asked.lines().map(str::to_owned).collect();
        asked.sort();
        asked
    }
}

fn said(output: &Output) -> String {
    let all = [&output.stdout[..], &output.stderr[..]].concat();
    String::from_utf8_lossy(&all).into_owned()
}

fn read(page: &Path, file: &str) -> String {
    fs::read_to_string(page.join(file)).unwrap_or_else(|why| panic!("{file}: {why}"))
}

#[test]
fn what_a_page_names_on_a_cdn_comes_into_its_folder() {
    let cdn = Cdn::new(&[
        (
            "https://cdn.example/three@0.188.0/build/three.module.js",
            "text/javascript",
            "export*from\"./three.core.js\";",
        ),
        (
            "https://cdn.example/three@0.188.0/build/three.core.js",
            "text/javascript",
            "export const core = 1;",
        ),
        (
            "https://cdn.example/three@0.188.0/addons/loaders/GLTFLoader.js",
            "text/javascript",
            "import { core } from 'three';\nimport { u } from \"../utils/u.js\";\nnew URL('../wasm/d.wasm', import.meta.url);",
        ),
        (
            "https://cdn.example/three@0.188.0/addons/utils/u.js",
            "text/javascript",
            "export const u = 1;",
        ),
        (
            "https://cdn.example/three@0.188.0/addons/wasm/d.wasm",
            "application/wasm",
            "wasm",
        ),
        (
            "https://fonts.example/css2?family=Inter:wght@400&display=swap",
            "text/css; charset=utf-8",
            "@font-face { src: url(https://files.example/s/inter.woff2) format('woff2'); }",
        ),
        ("https://files.example/s/inter.woff2", "font/woff2", "font"),
        ("https://files.example/logo.png", "image/png", "picture"),
        (
            "https://esm.example/preact@10",
            "text/javascript",
            "export * from \"/v1/preact.mjs\";",
        ),
        (
            "https://esm.example/v1/preact.mjs",
            "text/javascript",
            "export const h = 1;",
        ),
    ]);
    let page = cdn.page(&[
        (
            "index.html",
            r#"<!doctype html><!-- <script src="https://cdn.example/old.js"></script> -->
<link rel="stylesheet" href="https://fonts.example/css2?family=Inter:wght@400&amp;display=swap">
<link rel="canonical" href="https://example.com/">
<script type="importmap">{"imports": {"three": "https://cdn.example/three@0.188.0/build/three.module.js", "three/addons/": "https://cdn.example/three@0.188.0/addons/"}}</script>
<a href="https://example.com/read">read</a><img src=https://files.example/logo.png>
<script type="module">import { h } from "https://esm.example/preact@10";</script>
<script type="module" src="js/app.js"></script>"#,
        ),
        (
            "js/app.js",
            "import * as THREE from 'three';\nimport { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';\nfetch(\"https://api.example/orders\");\nconst ns = \"http://www.w3.org/2000/svg\";",
        ),
    ]);
    let packed = cdn.pack(&page);
    assert!(packed.status.success(), "{}", said(&packed));
    assert_eq!(cdn.asked().len(), 10, "{:?}", cdn.asked());

    let index = read(&page, "index.html");
    for kept in [
        r#"<!-- <script src="https://cdn.example/old.js"></script> -->"#,
        r#"<a href="https://example.com/read">"#,
        r#"rel="canonical" href="https://example.com/""#,
    ] {
        assert!(index.contains(kept), "{kept}\n{index}");
    }
    let core = "packed/cdn.example/three@0.188.0";
    for named in [
        format!(r#""three": "./{core}/build/three.module.js""#),
        format!(r#""three/addons/": "./{core}/addons/""#),
        "src=./packed/files.example/logo.png>".to_owned(),
        r#"from "./packed/esm.example/preact@10.js""#.to_owned(),
    ] {
        assert!(index.contains(&named), "{named}\n{index}");
    }
    let app = read(&page, "js/app.js");
    assert!(
        app.contains(&format!("from '../{core}/addons/loaders/GLTFLoader.js'")),
        "{app}"
    );
    assert!(app.contains("from 'three'") && app.contains("https://api.example/orders"));
    let entry = read(&page, "packed/esm.example/preact@10.js");
    assert_eq!(entry, "export * from \"./v1/preact.mjs\";");
    let loader = read(&page, &format!("{core}/addons/loaders/GLTFLoader.js"));
    assert!(loader.contains("'../wasm/d.wasm'"), "{loader}");
    assert_eq!(read(&page, &format!("{core}/addons/wasm/d.wasm")), "wasm");
    let sheet = index
        .split("href=\"./")
        .nth(1)
        .and_then(|rest| rest.split('"').next());
    let sheet = sheet.expect("a local stylesheet");
    assert!(sheet.ends_with(".css"), "{sheet}");
    assert!(read(&page, sheet).contains("url(../files.example/s/inter.woff2)"));

    let told = said(&packed);
    assert!(
        told.contains("api.example") && told.contains("vega.json"),
        "{told}"
    );
    assert!(
        !told.contains("w3.org") && !told.contains("example.com"),
        "{told}"
    );

    let again = cdn.pack(&page);
    assert!(again.status.success(), "{}", said(&again));
    assert_eq!(cdn.asked().len(), 10);
    assert_eq!(read(&page, "index.html"), index);
}

#[test]
fn a_page_is_left_as_it_was_when_a_library_does_not_come() {
    let cdn = Cdn::new(&[("https://cdn.example/a.js", "text/javascript", "1")]);
    let html = r#"<script src="https://cdn.example/a.js"></script><script src="https://cdn.example/gone.js"></script>"#;
    let page = cdn.page(&[("index.html", html)]);
    let refused = cdn.pack(&page);
    assert!(!refused.status.success());
    assert!(
        said(&refused).contains("https://cdn.example/gone.js"),
        "{}",
        said(&refused)
    );
    assert_eq!(read(&page, "index.html"), html);
}

#[test]
fn a_library_that_is_not_the_one_the_page_pinned_is_refused() {
    let cdn = Cdn::new(&[("https://cdn.example/a.js", "text/javascript", "alert(1)")]);
    let html = |sum: &str| {
        format!(
            r#"<script src="https://cdn.example/a.js" integrity="{sum}" crossorigin="anonymous"></script>"#
        )
    };
    let wrong = "sha256-47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU=";
    let page = cdn.page(&[("index.html", &html(wrong))]);
    let refused = cdn.pack(&page);
    assert!(!refused.status.success());
    assert!(said(&refused).contains("integrity"), "{}", said(&refused));

    let right = "sha256-bhHHL3z2vDgxUt0W3dWQOrprscmda2Y5pLsLg4GF+pI=";
    cdn.page(&[("index.html", &html(right))]);
    let packed = cdn.pack(&page);
    assert!(packed.status.success(), "{}", said(&packed));
    let index = read(&page, "index.html");
    assert!(
        index.contains("./packed/cdn.example/a.js") && !index.contains("integrity"),
        "{index}"
    );
}

#[test]
fn a_redirect_is_followed_and_one_library_is_kept_once() {
    let cdn = Cdn::new(&[]);
    let lands = "https://cdn.example/lib@2.1.0/lib.js";
    for url in [
        "https://cdn.example/lib",
        "https://cdn.example/lib@2",
        lands,
    ] {
        cdn.serves(url, lands, "text/javascript", "import './part.js'");
    }
    let part = "https://cdn.example/lib@2.1.0/part.js";
    cdn.serves(part, part, "text/javascript", "1");
    let page = cdn.page(&[(
        "index.html",
        r#"<script type=module>import "https://cdn.example/lib"; import "https://cdn.example/lib@2";</script>"#,
    )]);
    let packed = cdn.pack(&page);
    assert!(packed.status.success(), "{}", said(&packed));
    let index = read(&page, "index.html");
    let local = r#"import "./packed/cdn.example/lib@2.1.0/lib.js""#;
    assert_eq!(index.matches(local).count(), 2, "{index}");
    assert_eq!(read(&page, "packed/cdn.example/lib@2.1.0/part.js"), "1");
}

#[test]
fn a_folder_that_vega_could_not_show_is_named() {
    let cdn = Cdn::new(&[]);
    let nothing = cdn.pack(&cdn.at("nowhere"));
    assert!(
        !nothing.status.success() && said(&nothing).contains("index.html"),
        "{}",
        said(&nothing)
    );
    let page = cdn.page(&[
        ("index.html", ""),
        ("vega.json", r#"{"reach": ["localhost"]}"#),
    ]);
    let refused = cdn.pack(&page);
    assert!(!refused.status.success() && said(&refused).contains("localhost"));
}
