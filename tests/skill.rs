/// Tests for the piggybank skill file (SKILL.md) content.
/// Validates acceptance criteria from ticket #9.

const SKILL: &str = include_str!("../skills/piggybank/SKILL.md");

#[test]
fn frontmatter_has_only_name_and_description() {
    let lines: Vec<&str> = SKILL.lines().collect();
    assert_eq!(lines[0], "---", "must start with frontmatter delimiter");
    let end = lines[1..].iter().position(|l| *l == "---").unwrap() + 1;
    let fm: Vec<&str> = lines[1..end].iter().copied().collect();
    assert_eq!(fm.len(), 2, "frontmatter must have exactly 2 fields");
    assert!(fm[0].starts_with("name:"), "first field must be name");
    assert!(fm[1].starts_with("description:"), "second field must be description");
}

#[test]
fn body_explains_markers() {
    let body = SKILL.split("---").nth(2).unwrap();
    assert!(body.contains("[oink#"), "must mention oink marker syntax");
}

#[test]
fn body_says_no_rerun() {
    let body = SKILL.split("---").nth(2).unwrap().to_lowercase();
    assert!(
        body.contains("rerun") || body.contains("re-run") || body.contains("don't rerun")
            || body.contains("never rerun"),
        "must say not to rerun commands"
    );
}

#[test]
fn body_mentions_show_recovery() {
    let body = SKILL.split("---").nth(2).unwrap();
    assert!(body.contains("piggybank show"), "must mention piggybank show for recovery");
}

#[test]
fn body_mentions_install_offer() {
    let body = SKILL.split("---").nth(2).unwrap();
    assert!(body.contains("install.sh"), "must mention install.sh");
    let lower = body.to_lowercase();
    assert!(
        lower.contains("consent") || lower.contains("permission") || lower.contains("only with"),
        "must mention requiring user consent for install"
    );
}

#[test]
fn body_mentions_not_on_path() {
    let body = SKILL.split("---").nth(2).unwrap();
    assert!(body.contains("PATH"), "must mention PATH check");
}
