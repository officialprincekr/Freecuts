## What

<!-- One paragraph: what changed and why. -->

## Parity rows

<!-- If this ticks a row in docs/parity.md, list it: e.g. "Timeline & editing #3". -->

## Checklist

- [ ] Every mutation goes through a `Command` (apply/undo)
- [ ] Integer time only (no float clip identity)
- [ ] `cargo test --workspace` passes
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` passes
- [ ] Golden-render test added/updated for new filters or transitions
- [ ] Parity matrix row has an automated acceptance test
- [ ] No new network calls on first run without an account
