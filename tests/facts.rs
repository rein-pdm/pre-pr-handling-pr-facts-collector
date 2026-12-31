//! Runs the binary against a stub `gh` and stub helper scripts. Each stub
//! answers from an environment variable, so a test sets the facts it needs.
use serde_json::Value;
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    process::{Command, Output},
};

const BIN: &str = env!("CARGO_BIN_EXE_pre-pr-handling-pr-facts-collector");

const GH_STUB: &str = r#"#!/bin/sh
case "$*" in
  "api user --jq .login") echo "$STUB_LOGIN" ;;
  *"--json state"*) echo "$STUB_STATE" ;;
  *"--json isCrossRepository"*) echo "$STUB_CROSS" ;;
  *"--json author"*) echo "$STUB_AUTHOR" ;;
  *) exit 1 ;;
esac
"#;

/// A helper that prints `$VAR`, or the default. The value `fail` makes it exit 1.
fn helper(var: &str, default: &str) -> String {
    format!(
        "#!/bin/sh\nv=\"${{{var}:-{default}}}\"\n[ \"$v\" = fail ] && exit 1\necho \"$v\"\n"
    )
}

struct Sandbox {
    root: PathBuf,
}

impl Sandbox {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("pr-facts-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for dir in ["bin", "helpers", "sync/scripts", "label/scripts"] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        let gh = root.join("bin/gh");
        fs::write(&gh, GH_STUB).unwrap();
        fs::set_permissions(&gh, fs::Permissions::from_mode(0o755)).unwrap();
        let files = [
            ("helpers/own-repo.sh", helper("STUB_OWN", "yes")),
            ("helpers/split-parts.sh", helper("STUB_SPLIT", "none")),
            ("helpers/long-lived-head.sh", helper("STUB_LONG", "true")),
            ("helpers/base-merged.sh", helper("STUB_BASE", "no")),
            ("helpers/ci-minutes.sh", helper("STUB_CI", "100")),
            ("sync/scripts/needs-sync.sh", helper("STUB_SYNC", "current")),
            ("label/scripts/label-pr.sh", helper("STUB_LABEL", "labelled")),
        ];
        for (path, body) in files {
            fs::write(root.join(path), body).unwrap();
        }
        Sandbox { root }
    }

    /// Run the binary. The `env` pairs override the stub defaults.
    fn run(&self, args: &[&str], env: &[(&str, &str)]) -> Output {
        let path = format!(
            "{}:{}",
            self.root.join("bin").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let defaults = [
            ("STUB_STATE", "open"),
            ("STUB_CROSS", "false"),
            ("STUB_AUTHOR", "someone"),
            ("STUB_LOGIN", "someone"),
        ];
        let mut cmd = Command::new(BIN);
        cmd.args(args)
            .env("PATH", path)
            .env("PR_HANDLING_SCRIPTS", self.root.join("helpers"))
            .env("PR_SYNC_DIR", self.root.join("sync"))
            .env("PR_LABEL_DIR", self.root.join("label"))
            .env("GH_RETRY_SLEEP", "0")
            .env("GH_RETRY_RATE_SLEEP", "0")
            .env_remove("OWNER_DECISION");
        for (k, v) in defaults.into_iter().chain(env.iter().copied()) {
            cmd.env(k, v);
        }
        cmd.output().unwrap()
    }

    fn facts(&self, pr: &str, env: &[(&str, &str)]) -> Value {
        let out = self.run(&[pr], env);
        assert!(out.status.success(), "exit: {:?}", out.status);
        serde_json::from_slice(&out.stdout).unwrap()
    }
}

#[test]
fn usage_without_a_pr_exits_2() {
    let sb = Sandbox::new("usage");
    assert_eq!(sb.run(&[], &[]).status.code(), Some(2));
    assert_eq!(sb.run(&["not-a-pr"], &[]).status.code(), Some(2));
}

#[test]
fn open_pr_of_ours_gives_the_fast_path() {
    let sb = Sandbox::new("open");
    let v = sb.facts("fideslayer/web#1650", &[]);
    assert_eq!(v["state"], "open");
    assert_eq!(v["split_parts"], "none");
    assert_eq!(v["needs_sync"], "current");
    assert_eq!(v["label"], "settled");
    assert_eq!(v["repo"], "fideslayer/web");
    assert_eq!(v["owner_decision_unset"], true);
    assert_eq!(v["fast_path"], true);
    assert_eq!(v["dependabot"], false);
}

#[test]
fn obsolete_sync_of_an_open_pr_is_current() {
    let sb = Sandbox::new("obsolete-sync");
    let v = sb.facts("fideslayer/web#1650", &[("STUB_SYNC", "obsolete")]);
    assert_eq!(v["needs_sync"], "current");
}

#[test]
fn merged_pr_gives_error_for_the_open_only_facts() {
    let sb = Sandbox::new("merged");
    let v = sb.facts("fideslayer/web#1650", &[("STUB_STATE", "MERGED")]);
    assert_eq!(v["state"], "merged");
    assert_eq!(v["split_parts"], "error");
    assert_eq!(v["needs_sync"], "error");
    assert_eq!(v["label"], "error");
    assert_eq!(v["fast_path"], false);
}

#[test]
fn missing_label_is_reported() {
    let sb = Sandbox::new("missing");
    let v = sb.facts("fideslayer/web#1650", &[("STUB_LABEL", "missing")]);
    assert_eq!(v["label"], "missing");
}

#[test]
fn failed_label_check_is_error() {
    let sb = Sandbox::new("label-fail");
    let v = sb.facts("fideslayer/web#1650", &[("STUB_LABEL", "fail")]);
    assert_eq!(v["label"], "error");
}

#[test]
fn unknown_ownership_is_error_and_no_fast_path() {
    let sb = Sandbox::new("own-fail");
    let v = sb.facts("fideslayer/web#1650", &[("STUB_OWN", "fail")]);
    assert_eq!(v["label"], "error");
    assert_eq!(v["fast_path"], false);
}

#[test]
fn dependabot_pr_of_ours_is_dependabot() {
    let sb = Sandbox::new("dependabot");
    let v = sb.facts("rein-pdm/pr-pick-rs#9", &[("STUB_AUTHOR", "app/dependabot")]);
    assert_eq!(v["fast_path"], true);
    assert_eq!(v["dependabot"], true);
}

#[test]
fn guiddeco_pr_of_another_author_takes_the_normal_path() {
    let sb = Sandbox::new("guiddeco");
    let v = sb.facts(
        "guiddeco/app#7",
        &[("STUB_LOGIN", "me"), ("STUB_AUTHOR", "other")],
    );
    assert_eq!(v["fast_path"], false);
    assert_eq!(v["dependabot"], false);
}

#[test]
fn head_in_a_fork_is_not_fast() {
    let sb = Sandbox::new("fork");
    let v = sb.facts("fideslayer/web#1650", &[("STUB_CROSS", "true")]);
    assert_eq!(v["fast_path"], false);
}

#[test]
fn owner_decision_set_is_not_unset() {
    let sb = Sandbox::new("decision");
    let v = sb.facts("fideslayer/web#1650", &[("OWNER_DECISION", "approve")]);
    assert_eq!(v["owner_decision_unset"], false);
}

#[test]
fn branch_mode_gives_the_branch_facts() {
    let sb = Sandbox::new("branch");
    let out = sb.run(
        &["guiddeco/app#7", "branch"],
        &[("STUB_LONG", "false"), ("STUB_BASE", "closed by owner"), ("STUB_CI", "400")],
    );
    assert!(out.status.success());
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["own_repo"], true);
    assert_eq!(v["long_lived"], "no");
    assert_eq!(v["base_merged"], "closed");
    assert_eq!(v["early"], true);
}
