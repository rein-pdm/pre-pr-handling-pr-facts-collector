# pre-pr-handling-pr-facts-collector

The Rust port of `pr-facts.sh`, the read-only fact collector of the Rein program `pr-handling`. It prints the facts of one pull request as one JSON line.

## Install

```sh
cargo install --git https://github.com/rein-pdm/pre-pr-handling-pr-facts-collector --locked
```

It needs `gh` and `bash`. The helper scripts stay in bash. The binary calls them.

## Use

```sh
pre-pr-handling-pr-facts-collector fideslayer/web#1650
pre-pr-handling-pr-facts-collector https://github.com/fideslayer/web/pull/1650
pre-pr-handling-pr-facts-collector fideslayer/web#1650 branch
```

With no second argument it prints the pull request facts:

| Field | Meaning |
|-------|---------|
| `state` | `open`, `merged`, `closed` or `error` |
| `owner_decision_unset` | `true` when `OWNER_DECISION` is unset, empty or `-` |
| `split_parts` | `merged`, `open`, `rework`, `none` or `error` (open PRs only) |
| `needs_sync` | `sync`, `current` or `error` (open PRs only) |
| `label` | `missing`, `settled` or `error` (open PRs only) |
| `repo` | `owner/repo` of the PR |
| `fast_path` | `true` when the PR is open, the repo is ours, the head is not in a fork, and for a guiddeco PR the author is the `gh` login |
| `dependabot` | `true` when `fast_path` and the author is Dependabot |

With the second argument `branch` it prints the branch facts: `own_repo`, `long_lived` (`yes`, `no` or `unread`), `base_merged` (`yes`, `no`, `closed` or `error`) and `early`.

A failed read gives `error` for its field. It never guesses. A failed label check writes its cause to stderr and the run goes on.

Exit codes: `0` on success, `2` on bad usage.

## Environment

| Variable | Default | Meaning |
|----------|---------|---------|
| `PR_HANDLING_SCRIPTS` | `~/.config/rein/programs/npm/node_modules/pr-handling/scripts` | The `pr-handling` helper scripts |
| `PR_SYNC_DIR` | `~/.config/rein/programs/npm/node_modules/pr-sync` | The `pr-sync` program folder |
| `PR_LABEL_DIR` | `~/.config/rein/programs/npm/node_modules/pr-label` | The `pr-label` program folder |
| `OWNER_DECISION` | unset | Read only for `owner_decision_unset` |
| `GH_RETRY_SLEEP` | `15` | Seconds to wait before the one retry of a transient error |
| `GH_RETRY_RATE_SLEEP` | `60` | Seconds to wait before the retry of a rate limit |
| `GH_RETRY_404` | unset | Set to `no` to leave HTTP 404 out of the retried errors |

## Tests

```sh
cargo test
```

The integration tests run the binary with a stub `gh` and stub helper scripts. They need no network.

## License

[PolyForm Shield 1.0.0](LICENSE).
