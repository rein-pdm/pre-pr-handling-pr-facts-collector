/// A pull request named by its full URL or by `owner/repo#N`.
#[derive(Debug, Clone, PartialEq)]
pub struct PrRef {
    pub owner: String,
    pub repo: String,
    pub url: String,
}

impl PrRef {
    /// The `owner/repo` part, as gh and the helper scripts take it.
    pub fn slug(&self) -> String {
        format!("{}/{}", self.owner, self.repo)
    }
}

fn is_name(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

fn is_number(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// Parse a pull request URL or `owner/repo#N`. Any other text gives None.
pub fn parse(arg: &str) -> Option<PrRef> {
    let (owner, repo, number) = if let Some(rest) = arg.strip_prefix("https://github.com/") {
        let rest = rest.strip_suffix('/').unwrap_or(rest);
        let parts: Vec<&str> = rest.split('/').collect();
        let [owner, repo, "pull", number] = parts[..] else {
            return None;
        };
        if owner.is_empty() || repo.is_empty() {
            return None;
        }
        (owner, repo, number)
    } else {
        let (path, number) = arg.split_once('#')?;
        let (owner, repo) = path.split_once('/')?;
        if !is_name(owner) || !is_name(repo) {
            return None;
        }
        (owner, repo, number)
    };
    if !is_number(number) {
        return None;
    }
    Some(PrRef {
        owner: owner.to_string(),
        repo: repo.to_string(),
        url: format!("https://github.com/{owner}/{repo}/pull/{number}"),
    })
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn reads_url_and_short_form() {
        let url = parse("https://github.com/fideslayer/web/pull/1650/").unwrap();
        assert_eq!(url.url, "https://github.com/fideslayer/web/pull/1650");
        let short = parse("fideslayer/web#1650").unwrap();
        assert_eq!(short, url);
    }

    #[test]
    fn rejects_other_text() {
        assert!(parse("").is_none());
        assert!(parse("fideslayer/web").is_none());
        assert!(parse("fideslayer/web#x").is_none());
        assert!(parse("https://github.com/fideslayer/web/issues/3").is_none());
        assert!(parse("a/b/c#1").is_none());
    }
}
