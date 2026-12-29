#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const CURL: &str = r#"#!/bin/sh
while [ $# -gt 1 ]; do
  [ "$1" = --output ] && out=$2
  [ "$1" = --globoff ] && plain=yes
  shift
done
echo "$1" >> "$CDN/asked"
case "$1" in *\[*) [ "$plain" ] || { echo "curl: (3) bad range" >&2; exit 3; };; esac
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

fn packed(cdn: &Cdn, page: &Path) -> String {
    let output = cdn.pack(page);
    assert!(output.status.success(), "{}", said(&output));
    said(&output)
}

fn script(url: &str, body: &str) -> (String, String) {
    (url.to_owned(), body.to_owned())
}

fn scripts(served: &[(String, String)]) -> Cdn {
    let cdn = Cdn::new(&[]);
    for (url, body) in served {
        cdn.serves(url, url, "text/javascript", body);
    }
    cdn
}

#[test]
fn words_in_a_comment_or_a_message_of_a_library_are_not_its_imports() {
    let body = r#"// will be loaded from 'https://nowhere.example/model.bin'
/**
 * import { A } from 'https://nowhere.example/doc.js';
 */
import { b } from './b.js';
export { c } from "./c.js"
import d, { e as f } from './d.js'; import './e.js';
throw "write import x from './module' instead";
new URL("./gone.wasm", import.meta.url);
"#;
    let mut served = vec![script("https://cdn.example/a.js", body)];
    for name in ["b", "c", "d", "e"] {
        served.push(script(&format!("https://cdn.example/{name}.js"), "1"));
    }
    let cdn = scripts(&served);
    let page = cdn.page(&[(
        "index.html",
        r#"<script type=module src="https://cdn.example/a.js"></script>"#,
    )]);
    let told = packed(&cdn, &page);
    for name in ["b", "c", "d", "e"] {
        assert_eq!(read(&page, &format!("packed/cdn.example/{name}.js")), "1");
    }
    assert!(
        !cdn.asked().iter().any(|url| url.contains("nowhere")),
        "{:?}",
        cdn.asked()
    );
    for left_out in [
        "https://cdn.example/module",
        "https://cdn.example/gone.wasm",
    ] {
        assert!(told.contains(left_out), "{told}");
    }
}

#[test]
fn an_addon_named_after_the_first_packing_comes_with_the_second() {
    let cdn = scripts(&[
        script("https://cdn.example/three/addons/a.js", "1"),
        script("https://cdn.example/three/addons/b.js", "2"),
    ]);
    let page = cdn.page(&[
        ("index.html", r#"<script type="importmap">{"imports": {"three/addons/": "https://cdn.example/three/addons/"}}</script>"#),
        ("app.js", "import 'three/addons/a.js';"),
    ]);
    packed(&cdn, &page);
    cdn.page(&[("app.js", "import 'three/addons/b.js';")]);
    packed(&cdn, &page);
    assert_eq!(read(&page, "packed/cdn.example/three/addons/b.js"), "2");
    assert_eq!(
        read(&page, "app.js"),
        "import './packed/cdn.example/three/addons/b.js';"
    );
}

#[test]
fn every_address_gets_a_file_of_its_own_that_a_page_can_reach() {
    let served = [
        ("https://cdn.example/lib/", "a folder"),
        ("https://cdn.example/lib/index.js", "its index"),
        ("https://cdn.example/a/b.js", "one"),
        ("https://cdn.example/a//b.js", "two"),
        ("https://cdn.example/npm/chart.js", "chart"),
        (
            "https://cdn.example/npm/chart.js/dist/helpers.js",
            "helpers",
        ),
        ("https://cdn.example/Inter[opsz,wght].js", "brackets"),
        ("https://cdn.example/.hidden/x.js", "hidden"),
    ];
    let cdn = scripts(&served.map(|(url, body)| script(url, body)));
    fs::remove_file(cdn.at("https___cdn.example_a__b.js")).expect("served apart");
    cdn.serves(served[3].0, served[3].0, "text/javascript", served[3].1);
    let tags = served.map(|(url, _)| format!("<script src=\"{url}\"></script>"));
    let page = cdn.page(&[("index.html", &tags.concat())]);
    packed(&cdn, &page);
    let index = read(&page, "index.html");
    let places: Vec<&str> = index
        .split("src=\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .collect();
    assert_eq!(places.len(), served.len());
    for (place, (url, body)) in places.iter().zip(served) {
        assert!(
            place.starts_with("./packed/") && place.ends_with(".js"),
            "{place}"
        );
        assert!(!place[2..].contains("/."), "{place} is hidden");
        assert_eq!(read(&page, place), body, "{url}");
    }
}

#[test]
fn odd_but_common_markup_is_read_as_a_browser_reads_it() {
    let picture = "https://img.example/w_300,h_200/p.jpg";
    let sprite = "https://img.example/s.svg";
    let cdn = Cdn::new(&[
        (picture, "image/jpeg", "p"),
        (sprite, "image/svg+xml", "s"),
        ("https://cdn.example/a.js", "text/javascript", "1"),
    ]);
    let html = format!(
        r##"<img srcset="{picture} 1x, {picture} 2x"><style>i {{ background: url({sprite}#icon) }}</style>
<script src="https://cdn.example/a.js" integrity=""></script><script src="http://old.example/x.js"></script>
<script type="importmap">{{"scopes": {{"https://cdn.example/lib/": {{"a": "https://cdn.example/a.js"}}}}}}</script>"##
    );
    let page = cdn.page(&[("index.html", &html)]);
    let told = packed(&cdn, &page);
    let index = read(&page, "index.html");
    let local = "./packed/img.example/w_300_h_200/p.";
    assert_eq!(index.matches(local).count(), 2, "{index}");
    assert!(
        index.contains(".jpg 1x, ./packed/") && index.contains(".jpg 2x"),
        "{index}"
    );
    assert!(
        index.contains("url(./packed/img.example/s.svg#icon)"),
        "{index}"
    );
    assert!(
        index.contains(r#"{"./packed/cdn.example/lib/": {"a": "./packed/cdn.example/a.js"}}"#),
        "{index}"
    );
    assert!(told.contains("http://old.example/x.js"), "{told}");
}

#[test]
fn a_broken_stylesheet_does_not_hold_up_the_packing() {
    let cdn = Cdn::new(&[]);
    let page = cdn.page(&[("index.html", ""), ("a.css", &"url( ".repeat(800_000))]);
    let started = std::time::Instant::now();
    packed(&cdn, &page);
    assert!(started.elapsed().as_secs() < 20);
}

fn importing(body: &str, brings: &[&str]) -> (Cdn, PathBuf, String) {
    let mut served = vec![script("https://cdn.example/a.js", body)];
    for name in brings {
        served.push(script(&format!("https://cdn.example/{name}.js"), "1"));
    }
    let cdn = scripts(&served);
    let page = cdn.page(&[(
        "index.html",
        r#"<script type=module src="https://cdn.example/a.js"></script>"#,
    )]);
    let told = packed(&cdn, &page);
    (cdn, page, told)
}

#[test]
fn an_import_comes_whatever_its_names_and_its_comments_are() {
    let body = r#"/*! a licence */import{importSPKI,exportJWK as export_}from"./b.js";export*from'./c.js';
export { exportPKCS8, exportSPKI } from './d.js'
import {
  a, // the first
  b, /* { the second */
} from './e.js';
import whole, * as all from /* here */ "./f.js";
export * as "a name" from "./g.js"; const glob = "src/**/*.js"; const late = import( /* webpackIgnore: true */ './h.js');
import { "odd name" as odd } from './i.js';
$import('./never.js'); thing.import('./never.js'); const { from } = "./never.js";
"#;
    let brings = ["b", "c", "d", "e", "f", "h", "i"];
    let (_cdn, page, told) = importing(body, &brings);
    for name in brings {
        assert_eq!(
            read(&page, &format!("packed/cdn.example/{name}.js")),
            "1",
            "{told}"
        );
    }
    assert!(!told.contains("never"), "{told}");
}

#[test]
fn an_old_import_in_a_comment_of_the_page_does_not_stop_the_packing() {
    let cdn = scripts(&[script("https://cdn.example/new.js", "1")]);
    let page = cdn.page(&[
        ("index.html", ""),
        (
            "app.js",
            "import n from 'https://cdn.example/new.js'; // was: import z from 'https://cdn.example/old.js'\n/*\nimport y from 'https://cdn.example/older.js';\n*/\n",
        ),
    ]);
    let told = packed(&cdn, &page);
    assert!(told.contains("https://cdn.example/old.js"), "{told}");
    assert!(read(&page, "app.js").starts_with("import n from './packed/cdn.example/new.js'"));
}

#[test]
fn a_long_line_of_imports_does_not_hold_up_the_packing() {
    let cdn = Cdn::new(&[]);
    let line = "import a from 'b';".repeat(150_000);
    let open = "import/*".repeat(100_000);
    let page = cdn.page(&[("index.html", ""), ("a.js", &line), ("b.js", &open)]);
    let started = std::time::Instant::now();
    packed(&cdn, &page);
    assert!(started.elapsed().as_secs() < 20);
}

#[test]
fn a_folder_that_got_another_name_on_disk_is_found_again() {
    let folders = [
        "https://cdn.example/gh/three.js/",
        "https://cdn.example:8443/a%20b/",
    ];
    for folder in folders {
        let served = ["a.js", "b.js"].map(|name| script(&format!("{folder}{name}"), name));
        let cdn = scripts(&served);
        let map =
            format!(r#"<script type="importmap">{{"imports": {{"lib/": "{folder}"}}}}</script>"#);
        let page = cdn.page(&[("index.html", &map), ("app.js", "import 'lib/a.js';")]);
        packed(&cdn, &page);
        cdn.page(&[("app.js", "import 'lib/b.js';")]);
        packed(&cdn, &page);
        let app = read(&page, "app.js");
        let place = app.trim_start_matches("import './").trim_end_matches("';");
        assert_eq!(read(&page, place), "b.js", "{app}");
    }
}

#[test]
fn a_comment_sign_in_a_string_and_an_address_in_backticks_hide_no_import() {
    let body = r#"/*! lib 1.0 */const a="image/*";const b=()=>import("./b.js");
/* */ const any = "*/*"; import("./c.js"); import(`./d.js`); import(`./${any}.js`);
"#;
    let (_cdn, page, told) = importing(body, &["b", "c", "d"]);
    for name in ["b", "c", "d"] {
        let place = format!("packed/cdn.example/{name}.js");
        assert!(page.join(&place).is_file(), "{place}: {told}");
    }
    assert!(!told.contains('$'), "{told}");
}
