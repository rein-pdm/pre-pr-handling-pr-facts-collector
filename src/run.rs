//! Run the commands that the facts need. Read their output the way the bash scripts did.
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The output as text, without its trailing newlines, as `$(...)` gives it.
pub fn text(out: &[u8]) -> String {
    String::from_utf8_lossy(out).trim_end_matches('\n').to_string()
}

/// The first line of the output, or None when the output is empty.
fn first_line(out: &str) -> Option<String> {
    let t = out.trim_end_matches('\n');
    (!t.is_empty()).then(|| t.lines().next().unwrap_or("").to_string())
}

/// The first line, or `error` when the command failed or printed nothing.
fn word_of(out: Option<String>) -> String {
    out.as_deref()
        .and_then(first_line)
        .unwrap_or_else(|| "error".to_string())
}

/// Run `gh` and give the first line of its output, or `error`. Its error text stays hidden.
pub fn gh_word(args: &[&str]) -> String {
    word_of(gh_retry(args, false))
}

/// Run `bash <script>` and give the first line of its output, or `error`. Its stderr stays hidden.
pub fn script_word(script: &Path, args: &[&str]) -> String {
    let out = Command::new("bash")
        .arg(script)
        .args(args)
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    word_of(out)
}

fn run_gh(args: &[&str]) -> (bool, String, String) {
    match Command::new("gh").args(args).output() {
        Ok(out) => (
            out.status.success(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        ),
        Err(e) => (false, String::new(), format!("{e}\n")),
    }
}

/// Run gh. On a transient error, wait and run it once more, as gh_retry does.
/// Give stdout on success. `show_err` writes gh's error text to stderr.
pub fn gh_retry(args: &[&str], show_err: bool) -> Option<String> {
    let (mut ok, mut out, mut err) = run_gh(args);
    if !ok && is_transient(&err) {
        if show_err {
            eprint!("{err}");
        }
        std::thread::sleep(Duration::from_secs(wait_secs(&err)));
        (ok, out, err) = run_gh(args);
    }
    if show_err {
        eprint!("{err}");
    }
    ok.then_some(out)
}

/// A TLS timeout, HTTP 401, 404, 429 or 5xx, or a rate limit. GH_RETRY_404=no drops 404.
fn is_transient(err: &str) -> bool {
    let l = err.to_lowercase();
    let tls = l.find("tls").is_some_and(|i| l[i..].contains("timeout"));
    let keep_404 = std::env::var("GH_RETRY_404").map_or(true, |v| v != "no");
    let http = |code: &str| l.contains(&format!("http {code}"));
    let server = l.match_indices("http 5").any(|(i, _)| {
        l.get(i + 6..i + 8)
            .is_some_and(|d| d.bytes().all(|b| b.is_ascii_digit()))
    });
    tls || l.contains("handshake timeout")
        || http("401")
        || (keep_404 && http("404"))
        || http("429")
        || server
        || l.contains("api rate limit exceeded")
        || l.contains("secondary rate limit")
        || (http("403") && l.contains("rate limit"))
}

/// A rate limit waits longer than other transient errors.
fn wait_secs(err: &str) -> u64 {
    let l = err.to_lowercase();
    let (var, default) = if l.contains("http 429") || l.contains("rate limit") {
        ("GH_RETRY_RATE_SLEEP", 60)
    } else {
        ("GH_RETRY_SLEEP", 15)
    };
    std::env::var(var)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

/// A code that the run log shows, so a failure finds its run.
pub fn run_code() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    format!("{secs}-{}", std::process::id())
}

#[cfg(test)]
mod tests {
    use super::{is_transient, wait_secs};

    #[test]
    fn retries_only_transient_errors() {
        assert!(is_transient("HTTP 502: bad gateway"));
        assert!(is_transient("API rate limit exceeded for user"));
        assert!(is_transient("HTTP 403: rate limit reached"));
        assert!(is_transient("Get: tls handshake timeout"));
        assert!(!is_transient("could not resolve pull request"));
    }

    #[test]
    fn rate_limit_waits_longer() {
        assert_eq!(wait_secs("secondary rate limit"), 60);
        assert_eq!(wait_secs("HTTP 502"), 15);
    }
}
