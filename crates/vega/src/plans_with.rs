use crate::fleet::Client;

pub const LABEL: &str = "vega.fleet.dev/plans-with";
const DEFAULT: &str = "default";
const VALUES: &str = "thurstack, plan-mode, skill:NAME, files:GLOB, none or default";

fn is_plain(text: &str, marks: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || marks.contains(c))
}

fn climbs(path: &str) -> bool {
    path.split('/').any(|part| part == "..")
}

fn is_known(value: &str) -> bool {
    match value.split_once(':') {
        None => ["thurstack", "plan-mode", "none", DEFAULT].contains(&value),
        Some(("skill", name)) => is_plain(name, "._:/-") && !climbs(name),
        Some(("files", glob)) => {
            is_plain(glob, "._/*?-") && !glob.starts_with('/') && !climbs(glob)
        }
        Some(_) => false,
    }
}

fn is_repository(name: &str) -> bool {
    name.split('/').count() > 1 && name.split('/').all(|part| is_plain(part, "._-"))
}

pub fn set(
    client: &Client,
    vega: &str,
    words: &[String],
    repository: Option<&str>,
) -> Result<String, String> {
    let [setting, value] = words else {
        return Err(format!(
            "set takes `address ORIGIN`, or `plans.with VALUE`: {VALUES}"
        ));
    };
    if setting != "plans.with" {
        return Err(format!(
            "the settings are plans.with and address, not {setting}"
        ));
    }
    if !is_known(value) {
        return Err(format!("plans.with takes {VALUES}, not {value}"));
    }
    if let Some(name) = repository.filter(|name| !is_repository(name)) {
        return Err(format!(
            "plans.with --repository takes OWNER/NAME, not {name}"
        ));
    }
    let key = repository.map_or_else(|| LABEL.to_owned(), |name| format!("{LABEL}.{name}"));
    let kept = if value == DEFAULT { "" } else { value };
    client
        .label(vega, &key, kept)
        .map_err(|why| why.to_string())?;
    let maker = match (value.as_str(), repository) {
        (DEFAULT, Some(_)) => "the same as elsewhere",
        (DEFAULT, None) => "the default, thurstack where a worker has its skills",
        (value, _) => value,
    };
    let whose = repository.map_or_else(|| "Plans".to_owned(), |name| format!("Plans for {name}"));
    Ok(format!("{whose} are made with: {maker}"))
}
