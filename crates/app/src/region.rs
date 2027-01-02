const OPT_IN: [&str; 45] = [
    "AT", "BE", "BG", "HR", "CY", "CZ", "DK", "EE", "FI", "FR", "DE", "GR", "HU", "IE", "IT", "LV", "LT", "LU", "MT",
    "NL", "PL", "PT", "RO", "SK", "SI", "ES", "SE", "IS", "LI", "NO", "GB", "CH", "AX", "GF", "GP", "MQ", "YT", "RE",
    "MF", "SJ", "GI", "GG", "IM", "JE", "UK",
];

const ELSEWHERE_IN_EUROPE: [&str; 25] = [
    "Andorra",
    "Astrakhan",
    "Chisinau",
    "Istanbul",
    "Kaliningrad",
    "Kiev",
    "Kirov",
    "Kyiv",
    "Minsk",
    "Monaco",
    "Moscow",
    "Podgorica",
    "Samara",
    "San_Marino",
    "Sarajevo",
    "Saratov",
    "Simferopol",
    "Skopje",
    "Tirane",
    "Tiraspol",
    "Ulyanovsk",
    "Uzhgorod",
    "Vatican",
    "Volgograd",
    "Zaporozhye",
];

const OPT_IN_ZONES: [&str; 25] = [
    "Africa/Ceuta",
    "America/Cayenne",
    "America/Guadeloupe",
    "America/Marigot",
    "America/Martinique",
    "Arctic/Longyearbyen",
    "Asia/Famagusta",
    "Asia/Nicosia",
    "Atlantic/Azores",
    "Atlantic/Canary",
    "Atlantic/Jan_Mayen",
    "Atlantic/Madeira",
    "Atlantic/Reykjavik",
    "CET",
    "EET",
    "Eire",
    "GB",
    "GB-Eire",
    "Iceland",
    "Indian/Mayotte",
    "Indian/Reunion",
    "MET",
    "Poland",
    "Portugal",
    "WET",
];

const UNKNOWN_ZONES: [&str; 4] = ["", "Etc/Unknown", "Factory", "Local"];

fn asks_first(country: &str) -> bool {
    OPT_IN.contains(&country.trim().to_ascii_uppercase().as_str())
}

fn zone_asks_first(zone: &str) -> bool {
    match zone.strip_prefix("Europe/") {
        Some(city) => !ELSEWHERE_IN_EUROPE.contains(&city),
        None => OPT_IN_ZONES.contains(&zone) || UNKNOWN_ZONES.contains(&zone),
    }
}

pub fn ticked(country: Option<&str>, zone: Option<&str>) -> bool {
    match (country, zone) {
        (Some(country), Some(zone)) => !asks_first(country) && !zone_asks_first(zone),
        _ => false,
    }
}

fn country_code(text: &str) -> Option<String> {
    let text = text.trim();
    (text.len() == 2 && text.chars().all(|c| c.is_ascii_alphabetic())).then(|| text.to_ascii_uppercase())
}

fn of_locale(locale: &str) -> Option<String> {
    let set = locale
        .split(['@', ';'])
        .find_map(|part| part.trim().strip_prefix("rg="))
        .and_then(|rg| country_code(rg.get(..2)?));
    let language = locale.trim().split(['@', '.', ';']).next().unwrap_or_default();
    set.or_else(|| language.split(['_', '-']).skip(1).find_map(country_code))
}

#[cfg_attr(not(windows), allow(dead_code))]
fn of_registry(text: &str) -> Option<String> {
    text.lines()
        .find(|line| line.contains("REG_SZ"))
        .and_then(|line| country_code(line.split_whitespace().last()?))
}

#[cfg(any(target_os = "macos", windows))]
fn said(program: &str, args: &[&str]) -> Option<String> {
    let out = klad_core::process::command(program).args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).to_string())
}

#[cfg(target_os = "macos")]
fn country() -> Option<String> {
    of_locale(&said("/usr/bin/defaults", &["read", "-g", "AppleLocale"])?)
}

#[cfg(windows)]
fn country() -> Option<String> {
    of_registry(&said(
        "reg",
        &["query", r"HKCU\Control Panel\International\Geo", "/v", "Name"],
    )?)
}

#[cfg(not(any(target_os = "macos", windows)))]
fn country() -> Option<String> {
    ["LC_ALL", "LC_MEASUREMENT", "LANG"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.is_empty())
        .and_then(|value| of_locale(&value))
}

pub fn ticked_here() -> bool {
    static HERE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *HERE.get_or_init(|| ticked(country().as_deref(), klad_trial::zone().as_deref()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_box_starts_empty_where_people_must_be_asked_first() {
        [
            (Some("BE"), Some("Europe/Brussels")),
            (Some("NO"), Some("Europe/Oslo")),
            (Some("GB"), Some("Europe/London")),
            (Some("CH"), Some("Europe/Zurich")),
            (Some("BE"), Some("America/New_York")),
            (Some("US"), Some("Europe/Paris")),
            (Some("US"), Some("Atlantic/Canary")),
            (Some("us"), Some("Europe/Somewhere_New")),
            (Some("US"), Some("")),
            (Some("US"), None),
            (None, Some("America/New_York")),
            (None, None),
        ]
        .into_iter()
        .for_each(|(country, zone)| assert!(!ticked(country, zone), "{country:?} {zone:?}"));
    }

    #[test]
    fn the_box_starts_ticked_elsewhere() {
        [
            ("US", "America/New_York"),
            ("CA", "America/Toronto"),
            ("JP", "Asia/Tokyo"),
            ("AU", "Australia/Sydney"),
            ("TR", "Europe/Istanbul"),
        ]
        .into_iter()
        .for_each(|(country, zone)| assert!(ticked(Some(country), Some(zone)), "{country} {zone}"));
    }

    #[test]
    fn every_eu_country_and_the_eea_are_on_the_list_once() {
        let mut seen = OPT_IN.to_vec();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), OPT_IN.len());
        let eu = "AT BE BG HR CY CZ DK EE FI FR DE GR HU IE IT LV LT LU MT NL PL PT RO SK SI ES SE";
        assert_eq!(eu.split(' ').count(), 27);
        eu.split(' ')
            .chain(["IS", "LI", "NO", "GB", "CH"])
            .for_each(|c| assert!(asks_first(c), "{c}"));
        ["US", "CA", "BR", "JP", "RS", "TR", "UA"]
            .iter()
            .for_each(|c| assert!(!asks_first(c), "{c}"));
    }

    #[test]
    fn a_region_is_read_from_what_each_system_says() {
        [
            ("en_BE\n", Some("BE")),
            ("en_US@rg=bezzzz", Some("BE")),
            ("zh-Hant_TW", Some("TW")),
            ("nl_BE.UTF-8", Some("BE")),
            ("en_US@currency=EUR", Some("US")),
            ("en", None),
            ("C.UTF-8", None),
            ("POSIX", None),
            ("es_419", None),
        ]
        .into_iter()
        .for_each(|(said, want)| assert_eq!(of_locale(said).as_deref(), want, "{said}"));
        let registry = "\r\nHKEY_CURRENT_USER\\Control Panel\\International\\Geo\r\n    Name    REG_SZ    BE\r\n\r\n";
        assert_eq!(of_registry(registry).as_deref(), Some("BE"));
        assert_eq!(of_registry("ERROR: nothing found"), None);
    }
}
