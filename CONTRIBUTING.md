# FreeCuts Contributing Guide

## Development workflow

1. **Fork** the repo and clone locally.
2. Run `scripts/issue-gen.sh` to regenerate the GitHub issue numbers from the parity matrix (optional — issues are pre‑created).
3. Create a branch: `git checkout -b feat/foo-bar`
4. Make changes — **every UI mutation must go through a serializable `Command`** in `freecuts-core`.
5. Run the test suite: `cd crates/freecuts-core && cargo test` (or `npm test` for web apps).
6. Ensure golden‑render tests pass (SSIM ≥ 0.995 across GPU backends).
7. Commit using Conventional Commits: `git commit -m "feat: add foo bar"`
8. Push and open a PR. The CI matrix will gate on:
   * All parity‑matrix issues green
   * Golden‑render coverage ≥ 100% of effects
   * Performance budgets met (scrub ≥ 24 fps at 1080p proxy, cold start < 2.5 s)
   * Crash‑recovery replay to last committed command

## Adding a new parity‑matrix feature
1. Add a row to `docs/parity.md` following the existing template.
2. Run `scripts/issue-gen.sh` to create the GitHub issue (or create it manually, referencing the row number).
3. Implement the feature in the appropriate crate.
4. Add a golden‑render test (12‑frame clip, SSIM ≥ 0.995).
5. Update `docs/parity-gaps.md` if the feature is cloud‑dependent.

## Code of conduct
See [CODE_OF_CONDUCT.md].