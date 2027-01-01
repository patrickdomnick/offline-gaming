## Summary

<!-- Briefly describe what changed and why. -->

## Verification

- [ ] `make verify-fast` passed (contracts, fmt, clippy, default-member tests)
- [ ] `make verify-full` or relevant E2E / `host-tv` check passed (if touching `client-web`, `server`, `host-tv`, or rules)
- [ ] No external URLs/CDNs, `navigator.gpu`, `SharedArrayBuffer`, or `serviceWorker` introduced in `crates/client-web`
- [ ] Hidden-card projection invariants preserved (no face-down values leaked to other players or TV view)
- [ ] Any new/updated `.github/workflows/*.yml` actions are pinned to 40-char commit SHAs
