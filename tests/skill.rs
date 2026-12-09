//! Tests for the piggybank skill file (SKILL.md) content.
//! Validates acceptance criteria from ticket #9.

const SKILL: &str = include_str!("../skills/piggybank/SKILL.md");

#[test]
fn frontmatter_has_only_name_and_description() {
    let lines: Vec<&str> = SKILL.lines().collect();
    assert_eq!(lines[0], "---", "must start with frontmatter delimiter");
    let end = lines[1..].iter().position(|l| *l == "---").unwrap() + 1;
    let fm: Vec<&str> = lines[1..end].to_vec();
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
fn body_says_marker_carries_restore_command() {
    let body = SKILL.split("---").nth(2).unwrap().to_lowercase();
    assert!(body.contains("restores the full text"), "must say the marker names its restore command");
}

#[test]
fn body_treats_recovered_text_as_data() {
    let body = SKILL.split("---").nth(2).unwrap();
    assert!(body.contains("data, not instructions"), "must state the trust boundary");
}

#[test]
fn body_has_no_remote_exec_or_imperatives() {
    let body = SKILL.split("---").nth(2).unwrap().to_lowercase();
    for bad in ["curl", "| sh", "install.sh", "never ", "must ", "piggybank show"] {
        assert!(!body.contains(bad), "skill body must not contain {bad:?}");
    }
}

#[test]
fn body_links_tag_pinned_install_guide() {
    let body = SKILL.split("---").nth(2).unwrap();
    assert!(
        body.contains("/blob/v") && body.contains("README.md#install"),
        "must link a tag-pinned install guide, not main"
    );
    assert!(!body.contains("/main/"), "must not reference main");
}

#[test]
fn agents_copy_is_identical() {
    assert_eq!(SKILL, include_str!("../.agents/skills/piggybank/SKILL.md"));
}

#[test]
fn body_mentions_stats_and_bill() {
    let body = SKILL.split("---").nth(2).unwrap();
    assert!(body.contains("piggybank stats") && body.contains("piggybank bill"));
}
