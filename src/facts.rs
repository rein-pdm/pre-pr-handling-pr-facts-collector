//! The read-only facts of a pull request. A step reads them once, not one command at a time.
use crate::pr_ref::PrRef;
use crate::run::{gh_retry, gh_word, run_code, script_word, text};
use serde::Serialize;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// Where the helper scripts live. The environment overrides the defaults.
pub struct Paths {
    /// pr-handling's scripts: split-parts.sh, own-repo.sh and the branch helpers.
    pub scripts: PathBuf,
    /// The pr-sync program folder: scripts/needs-sync.sh.
    pub sync: PathBuf,
    /// The pr-label program folder: scripts/label-pr.sh.
    pub label: PathBuf,
}

impl Paths {
    pub fn from_env() -> Self {
        let home = std::env::var("HOME").unwrap_or_default();
        let node = PathBuf::from(home).join(".config/rein/programs/npm/node_modules");
        Paths {
            scripts: env_path("PR_HANDLING_SCRIPTS")
                .unwrap_or_else(|| node.join("pr-handling/scripts")),
            sync: env_path("PR_SYNC_DIR").unwrap_or_else(|| resolved(node.join("pr-sync"))),
            label: env_path("PR_LABEL_DIR").unwrap_or_else(|| resolved(node.join("pr-label"))),
        }
    }
}

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// The real path of a default folder, as `readlink -f` gives it.
fn resolved(p: PathBuf) -> PathBuf {
    fs::canonicalize(&p).unwrap_or(p)
}

#[derive(Serialize)]
pub struct PrFacts {
    pub state: String,
    pub owner_decision_unset: bool,
    pub split_parts: String,
    pub needs_sync: String,
    pub label: String,
    pub repo: String,
    pub fast_path: bool,
    pub dependabot: bool,
}

#[derive(Serialize)]
pub struct BranchFacts {
    pub own_repo: bool,
    pub long_lived: String,
    pub base_merged: String,
    pub early: bool,
}

/// The facts at the start of a pass.
pub fn pr_facts(pr: &PrRef, paths: &Paths) -> PrFacts {
    let url = pr.url.as_str();
    let slug = pr.slug();
    let state = gh_word(&["pr", "view", url, "--json", "state", "--jq", ".state"]).to_lowercase();
    let open = state == "open";
    let (split_parts, needs_sync, label) = if open {
        (
            script_word(&paths.scripts.join("split-parts.sh"), &[url]),
            // needs-sync.sh says `obsolete` for an empty PR; pr-handling accepts `current`.
            match script_word(&paths.sync.join("scripts/needs-sync.sh"), &[url]).as_str() {
                "obsolete" => "current".to_string(),
                word => word.to_string(),
            },
            label_fact(pr, paths),
        )
    } else {
        ("error".into(), "error".into(), "error".into())
    };

    // fast_path: only a repo of ours, with a head that is not in a fork, may take
    // the critical short path. It runs the head's code and merges it.
    let mut fast_path = open
        && script_word(&paths.scripts.join("own-repo.sh"), &[&slug]) == "yes"
        && gh_word(&["pr", "view", url, "--json", "isCrossRepository", "--jq", ".isCrossRepository"])
            == "false";

    // A guiddeco PR of another author takes the normal path. A failed read does too.
    // dependabot is read only on the fast path.
    let mut dependabot = false;
    if fast_path {
        let author = match gh_retry(
            &["pr", "view", url, "--json", "author", "--jq", ".author.login"],
            true,
        ) {
            Some(out) if !out.trim().is_empty() => out.trim().to_string(),
            _ => {
                eprintln!(
                    "pre-pr-handling-pr-facts-collector: the author read of {url} failed, so the PR takes the normal path. See the cause above, if any. Run code: {}",
                    run_code()
                );
                "error".to_string()
            }
        };
        if pr.owner.eq_ignore_ascii_case("guiddeco") {
            let me = gh_word(&["api", "user", "--jq", ".login"]);
            if author == "error" || author != me {
                fast_path = false;
            }
        }
        dependabot = fast_path && author == "app/dependabot";
    }

    PrFacts {
        state,
        owner_decision_unset: owner_decision_unset(),
        split_parts,
        needs_sync,
        label,
        repo: slug,
        fast_path,
        dependabot,
    }
}

/// True when OWNER_DECISION is unset, empty or `-`.
fn owner_decision_unset() -> bool {
    !matches!(std::env::var("OWNER_DECISION"), Ok(v) if !v.is_empty() && v != "-")
}

/// `missing`, `settled` or `error`. A failed script's stderr shows in the run.
fn label_fact(pr: &PrRef, paths: &Paths) -> String {
    let own = Command::new("bash")
        .arg(paths.scripts.join("own-repo.sh"))
        .arg(pr.slug())
        .stderr(Stdio::inherit())
        .output();
    let mut found = String::new();
    if let Ok(out) = own
        && out.status.success()
    {
        if text(&out.stdout) != "yes" {
            return "settled".into();
        }
        found = label_check(pr, paths);
    }
    match found.as_str() {
        "missing" => "missing".into(),
        "labelled" | "skipped" => "settled".into(),
        _ => {
            let shown = if found.is_empty() { "none" } else { found.as_str() };
            eprintln!(
                "pre-pr-handling-pr-facts-collector: the label check of {} failed (answer: {shown}), so it gets no label in this pass. See the cause above, if any, and check that pr-label is installed. Run code: {}",
                pr.url,
                run_code()
            );
            "error".into()
        }
    }
}

/// The answer of `label-pr.sh <url> check`, or empty when the script fails.
fn label_check(pr: &PrRef, paths: &Paths) -> String {
    match Command::new("bash")
        .arg(paths.label.join("scripts/label-pr.sh"))
        .arg(&pr.url)
        .arg("check")
        .stderr(Stdio::inherit())
        .output()
    {
        Ok(out) if out.status.success() => text(&out.stdout),
        _ => String::new(),
    }
}

/// The facts of the repo and branch, read once at the entry of the branch update.
pub fn branch_facts(pr: &PrRef, paths: &Paths) -> BranchFacts {
    let slug = pr.slug();
    let own_repo = script_word(&paths.scripts.join("own-repo.sh"), &[&slug]) == "yes";
    let long_lived = match script_word(&paths.scripts.join("long-lived-head.sh"), &[&pr.url]).as_str() {
        "true" => "yes",
        "false" => "no",
        _ => "unread",
    }
    .to_string();
    let base_merged = match script_word(&paths.scripts.join("base-merged.sh"), &[&pr.url]).as_str() {
        "yes" => "yes",
        "no" => "no",
        s if s.starts_with("closed ") => "closed",
        _ => "error",
    }
    .to_string();
    // The early run needs a guiddeco repo of ours: the slower reads run only then.
    let early = own_repo
        && pr.owner.eq_ignore_ascii_case("guiddeco")
        && is_slow_ci(pr, paths, &slug);
    BranchFacts {
        own_repo,
        long_lived,
        base_merged,
        early,
    }
}

/// CI is slow (median above 300 s) and the head is not in a fork.
fn is_slow_ci(pr: &PrRef, paths: &Paths, slug: &str) -> bool {
    let slow = script_word(&paths.scripts.join("ci-minutes.sh"), &[slug]);
    let fork = gh_word(&["pr", "view", &pr.url, "--json", "isCrossRepository", "--jq", ".isCrossRepository"]);
    fork == "false" && is_decimal(&slow) && slow.parse::<f64>().is_ok_and(|s| s > 300.0)
}

/// Digits, with an optional fraction: the form ci-minutes.sh prints.
fn is_decimal(s: &str) -> bool {
    let mut parts = s.splitn(2, '.');
    let int = parts.next().unwrap_or("");
    let ok_int = !int.is_empty() && int.bytes().all(|b| b.is_ascii_digit());
    match parts.next() {
        None => ok_int,
        Some(frac) => ok_int && !frac.is_empty() && frac.bytes().all(|b| b.is_ascii_digit()),
    }
}

#[cfg(test)]
mod tests {
    use super::is_decimal;

    #[test]
    fn accepts_whole_and_fractional_minutes() {
        assert!(is_decimal("301"));
        assert!(is_decimal("301.5"));
        assert!(!is_decimal("5."));
        assert!(!is_decimal("1e3"));
        assert!(!is_decimal("error"));
    }
}
