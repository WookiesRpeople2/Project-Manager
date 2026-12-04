pub fn optional(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

pub fn or(name: &str, default: impl FnOnce() -> String) -> String {
    optional(name).unwrap_or_else(default)
}
