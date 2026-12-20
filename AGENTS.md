# Fun Editor

Use docs/development-plan.md for the product requirements. Extend the pinned Fulgur editor and preserve its notices. Run cargo fmt --all -- --check, cargo clippy --locked --all-targets --all-features -- -D warnings, cargo test --locked --all-features and cargo build --locked --release. Test remote file operations only on disposable fixtures. Keep local use offline and both English and Korean UI strings in sync.
