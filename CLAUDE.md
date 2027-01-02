# Working on this repository

Several people work here at the same time, each with their own Claude. These rules keep one
session from breaking or undoing the work of another. How the code is organised is in
[docs/DEVELOPMENT.md](docs/DEVELOPMENT.md).

## Before writing code

- Fetch `main` and start a new branch from it: one branch and one pull request per feature or fix.
- Read the open issues and the open pull requests, with the files they change. If someone is
  already on the same feature, or is rewriting the same code, say so to the person you work for
  before going on.
- Claim the work: assign the issue to your person, opening one if there is none, and open a draft
  pull request as soon as there is a first commit.

## While working

- Never push to `main`. Never force-push, rewrite or commit on a branch that isn't yours.
- Keep pull requests small. Don't reformat, rename or move code the task doesn't need: it
  conflicts with everyone else.
- Don't merge, close or change someone else's pull request unless your person asks.
- Merge `origin/main` into your branch often, and always before asking for the merge. Use a merge,
  not a rebase, so that nothing has to be force-pushed.

## Where conflicts happen

- `crates/am-ui/src/lib.rs`, `glass.rs` and `translations.txt` are touched by most features. Add
  your code in new functions or modules where you can.
- `translations.txt`: one blank line separates the texts. After resolving a conflict, keep both
  sides and check that line. A test fails if a text is missing.
- `Cargo.lock`: don't resolve it by hand. Take the one of `main`
  (`git checkout origin/main -- Cargo.lock`), then build, so that Cargo adds what you need.
- `migrations/`: add a new file named with the current date and time, `YYYYMMDDHHMMSS_name.sql`.
  Never edit one that is already in `main`. A build with a new migration changes the real database
  of the computer it runs on, and a build without that migration then can't open it: back the
  database up first.
- After a merge without conflicts the code can still be wrong. Read what `main` brought in the
  files you changed, and run the checks again.

## Before asking for the merge

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings -A clippy::chunks_exact_to_as_chunks
cargo test --workspace
```

The CI must be green on the pull request, on a branch that has the latest `main`. Never skip or
disable a test to get there. Pull requests are merged one at a time: whoever goes second updates
their branch and waits for the CI again.

A pull request that changes anything people can see must have pictures of it, before and after, or
a short video of what moves: without them it isn't accepted. For a change that can't be seen, write
"Nothing visible changes" in that section of the template.

## Versions and releases

Don't change `version` in `Cargo.toml`, tag or publish a release inside a feature pull request.
One person does it, in a separate pull request, when the others agree on what goes in.

## Never commit

Passwords, cookies, tokens, `session.json`, device files, account identifiers, network dumps or
personal paths.
