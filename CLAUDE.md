# Grubcraft: notes for contributors and Claude

## Before a pull request

- Run `scripts/pre-pr-check.sh --quick` before opening a pull request and
  before every push to one: formatting, rules numbers, clippy, packs (when art
  or the bake tools changed), the tests of the crates the branch changed, and golden
  replays and the map check when something they are built from changed. Do not run the full script first: GitHub CI runs
  everything on the PR, and running it twice only costs time.
- Fix failures locally. When CI finds one, fix it and re-run just that check
  (`cargo test -p <crate> <name>`, or `STRESS=name` below) before pushing.
- A PR's CI runs Linux and Windows only (except `update-rehearsal.yml`, on PRs
  that change how updates work).
  Windows' debug tests run on a PR only when it changes something of Windows'
  own (the `scope` job in `ci.yml`); main always runs them. After the merge, main builds the
  Mac app and publishes the "latest" build (the `Latest` workflow) and runs the Mac tests on their own
  (`Mac tests`). Neither "latest" nor a release waits for the Mac tests. After
  merging, check the first `Latest` and `Mac tests` runs that hold your commit without sitting waiting for them
  (set a reminder): a red one is yours to fix first, and one cancelled for want of a Mac is run again. For a
  change to Mac-only code, run `Mac tests` on the branch first, by hand.
- Golden replays in `replays/` must stay green. A change that alters how
  battles play out re-blesses them in the same PR, as `replays/README.md`
  describes.
- To run one stress scenario: `STRESS=name scripts/pre-pr-check.sh --quick`
  (for example `STRESS=gate`); CI runs the whole suite on every PR.

## Batched checks

- The slow runs are not per PR: the balance runs (Warlord contest, the
  sandbox Field Battle table and the balance tournament, which runs on a PR
  only with the `balance` label), the full map sweeps (`SWEEP=1`;
  a PR checks a quarter of the grown and lobby maps) and real-match
  screenshots run
  in `.github/workflows/batch.yml`, every six hours when main has moved, and
  by hand from the Actions tab. The stress scenarios and the Conquest soak
  take seconds, so they stay on every PR.
- Their reports are the `balance-report` and `match-screenshots` artifacts.
  A failure there is fixed before the next batch merges.
