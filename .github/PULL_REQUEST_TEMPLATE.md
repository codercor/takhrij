## Summary

- What does this PR change and why?

## Verification Checklist

- [ ] `python3 scripts/sync_crate_assets.py` run (if `data/` or `DATA_LICENSES.md` changed)
- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace`
- [ ] `takhrij advisory validate data/advisories` (if adding/editing advisories)
- [ ] `python3 bench/run_bench.py --all`
- [ ] Added regression test(s) covering the bug fix, citation rule, or advisory polarity
