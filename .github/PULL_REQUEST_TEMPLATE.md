## Summary

<!-- Briefly describe what this PR changes and why. -->

## Verification

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace --locked`

## Safety & Clean-Room Checklist

- [ ] No Square Enix binaries/installers, `dqxclarity` code/ZIPs, DragonHook `version.dll`, `.clpk` packs, or Microsoft CABs added.
- [ ] No existing `dqxclarity` `user_settings.ini` secrets or cache cookies read, modified, or exported.
- [ ] No shell interpolation (`sh -c`) introduced for external process launches.
- [ ] Claims in docs/PR descriptions are tagged accurately (`[EXPERIMENTALLY VERIFIED]`, `[CONFIRMED FROM SOURCE]`, `[UNTESTED]`, etc.).
