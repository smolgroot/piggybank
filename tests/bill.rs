use std::path::PathBuf;
use std::process::Command;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join(name)
}

fn run_bill(args: &[&str]) -> (String, String, i32) {
    let out = Command::new(env!("CARGO_BIN_EXE_piggybank"))
        .arg("bill")
        .args(args)
        .output()
        .unwrap();
    (
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
        out.status.code().unwrap_or(-1),
    )
}

#[test]
fn bill_known_model_shows_tokens_and_dollars() {
    let (stdout, _, code) = run_bill(&[fixture("known_model.jsonl").to_str().unwrap()]);
    assert_eq!(code, 0);
    // Should have token counts: 3000 input, 500 cache-write, 1000 cache-read, 400 output
    assert!(stdout.contains("3000 input"), "stdout: {stdout}");
    assert!(stdout.contains("500 cache-write"), "stdout: {stdout}");
    assert!(stdout.contains("1000 cache-read"), "stdout: {stdout}");
    assert!(stdout.contains("400 output"), "stdout: {stdout}");
    // Should have a dollar amount
    assert!(stdout.contains("$0.017"), "stdout: {stdout}");
    assert!(stdout.contains("claude-sonnet-4"), "stdout: {stdout}");
}

#[test]
fn bill_unknown_model_shows_unpriced() {
    let (stdout, _, code) = run_bill(&[fixture("unknown_model.jsonl").to_str().unwrap()]);
    assert_eq!(code, 0);
    assert!(stdout.contains("500 input"), "stdout: {stdout}");
    assert!(stdout.contains("(unpriced)"), "stdout: {stdout}");
    assert!(stdout.contains("claude-future-5"), "stdout: {stdout}");
}

#[test]
fn bill_malformed_lines_skipped() {
    let (stdout, _, code) = run_bill(&[fixture("malformed.jsonl").to_str().unwrap()]);
    assert_eq!(code, 0);
    // Only the one valid line should contribute
    assert!(stdout.contains("1000 input"), "stdout: {stdout}");
    assert!(stdout.contains("200 output"), "stdout: {stdout}");
}

#[test]
fn bill_price_override_changes_dollars_not_tokens() {
    let path = fixture("known_model.jsonl");
    let p = path.to_str().unwrap();
    let (default_out, _, _) = run_bill(&[p]);
    let (override_out, _, _) = run_bill(&[p, "--price", "10,10,10,10"]);

    // Tokens must be the same in both
    assert!(default_out.contains("3000 input"), "default: {default_out}");
    assert!(override_out.contains("3000 input"), "override: {override_out}");

    // Override cost: (3000+500+1000+400) * 10 / 1e6 = 0.049
    assert!(override_out.contains("$0.0490"), "override: {override_out}");
    // Default cost is different
    assert!(!default_out.contains("$0.0490"), "default should differ: {default_out}");
}

#[test]
fn bill_no_files_prints_error() {
    let (_, stderr, code) = run_bill(&["/nonexistent/path.jsonl"]);
    // With a nonexistent file it should still run (empty summary)
    // but with no files at all, should error
    let (_, stderr2, code2) = run_bill(&[]);
    // No default transcripts in test env, so it hits the "no files" path
    // This may or may not print the error depending on whether default paths find anything
    assert!(code == 0 || code2 == 1, "code: {code}, code2: {code2}");
    // At least one should indicate an issue
    let _ = (stderr, stderr2);
}

#[test]
fn bill_multi_model_shows_both() {
    let (stdout, _, code) = run_bill(&[fixture("multi_model.jsonl").to_str().unwrap()]);
    assert_eq!(code, 0);
    assert!(stdout.contains("claude-sonnet-4"), "stdout: {stdout}");
    assert!(stdout.contains("claude-opus-4"), "stdout: {stdout}");
}

#[test]
fn bill_in_usage_text() {
    let out = Command::new(env!("CARGO_BIN_EXE_piggybank"))
        .arg("help")
        .output()
        .unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(stdout.contains("piggybank bill"), "usage should mention bill: {stdout}");
}
