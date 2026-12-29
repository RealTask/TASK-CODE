use regex::Regex;
use std::sync::OnceLock;

fn patterns() -> &'static Vec<(Regex, &'static str)> {
    static P: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
    P.get_or_init(|| {
        let raw: &[(&str, &str)] = &[
            (r"sk-[A-Za-z0-9_\-]{16,}", "***"),
            (r"ghp_[A-Za-z0-9]{20,}", "***"),
            (r"github_pat_[A-Za-z0-9_]{20,}", "***"),
            (r"AKIA[0-9A-Z]{16}", "***"),
            (r"AIza[0-9A-Za-z_\-]{30,}", "***"),
            (r"xox[baprs]-[A-Za-z0-9\-]{10,}", "***"),
            (r#"(?i)Bearer\s+[A-Za-z0-9._\-]{10,}"#, "Bearer ***"),
            (r#"(?i)(api[_-]?key|access[_-]?token|secret|password)(\s*[=:]\s*)[\"']?[^\s\"']{6,}"#, "${1}${2}***"),
        ];
        raw.iter().map(|(re, rep)| (Regex::new(re).expect("valid redaction regex"), *rep)).collect()
    })
}

/// Replace likely secrets (API keys, tokens, passwords) with `***`.
pub fn redact_secrets(input: &str) -> String {
    let mut out = input.to_string();
    for (re, rep) in patterns() {
        out = re.replace_all(&out, *rep).into_owned();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_common_secret_shapes() {
        let s = "key=sk-ant-1234567890abcdefghijklmnop and ghp_abcdefghijklmnopqrstuvwxyz0123";
        let r = redact_secrets(s);
        assert!(!r.contains("sk-ant-1234"));
        assert!(!r.contains("ghp_abcdef"));
        assert!(r.contains("***"));
    }

    #[test]
    fn hides_bearer_and_password() {
        let r = redact_secrets("Authorization: Bearer abcdefghijklmnop\npassword = hunter2hunter2");
        assert!(!r.contains("abcdefghijklmnop"));
        assert!(!r.contains("hunter2hunter2"));
    }

    #[test]
    fn leaves_normal_text_alone() {
        let s = "the quick brown fox jumps over the lazy dog";
        assert_eq!(redact_secrets(s), s);
    }
}
