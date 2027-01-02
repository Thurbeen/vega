use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

use super::Copy;
use super::kinds::is_loaded_by_a_page;
use crate::text::decoded;
use crate::{markdown, pack, web};

const TEXT_LIMIT: u64 = 64 << 20;

pub(super) fn loaded_by(copy: &Path, file: &Path) -> BTreeSet<PathBuf> {
    let main = copy.join(file);
    let text = web::plain_file(&main, TEXT_LIMIT).unwrap_or_default();
    let text = String::from_utf8_lossy(&text);
    let is_markdown = Copy {
        folder: String::new(),
        main,
    }
    .markdown();
    let names = if is_markdown {
        markdown::pictures(&text)
    } else {
        pack::loaded_by(&file.to_string_lossy(), &text)
    };
    let found = names.iter().filter_map(|name| below(file, name));
    found.collect()
}

fn below(file: &Path, name: &str) -> Option<PathBuf> {
    let path = name.split(['?', '#']).next().unwrap_or_default();
    let path = decoded(path);
    if path.contains(['\\', ':', '\0']) || !is_loaded_by_a_page(&path) {
        return None;
    }
    let mut whole = file.parent()?.to_owned();
    for part in Path::new(&path).components() {
        match part {
            Component::Normal(part) if !part.to_string_lossy().starts_with('.') => whole.push(part),
            Component::ParentDir if whole.pop() => {}
            Component::CurDir => {}
            _ => return None,
        }
    }
    Some(whole)
}

pub(super) fn size_of(folder: &Path, named: &Path) -> Option<u64> {
    let file = fs::canonicalize(folder).ok()?.join(named);
    let is_no_link = fs::canonicalize(&file).is_ok_and(|real| real == file);
    let info = fs::metadata(&file).ok()?;
    (is_no_link && info.is_file()).then_some(info.len())
}
