# Source and binary notices

Fun Editor modifies [Fulgur v0.15.0](https://github.com/fulgur-app/Fulgur/tree/50910d90d9d023749b3ce5123ad1834139c34c6e). The original Apache-2.0 text remains in [LICENCE](../LICENCE). [NOTICE](../NOTICE) identifies the original authors and changes. For every modified upstream file, keep the original attribution and mark the change. Document replacement artwork in NOTICE. See [branding](../BRANDING.md) before distributing a fork.

## Verify a checkout

Use Python 3.11 or later and Git. If the checkout lacks the upstream commit, fetch just that revision. The check itself runs locally.

```sh
git fetch --no-tags --depth=1 https://github.com/fulgur-app/Fulgur.git 50910d90d9d023749b3ce5123ad1834139c34c6e
python3 scripts/check-notices.py
cargo deny --locked check advisories licenses
```

The script compares the original license and modified Rust files with the pinned revision. It also checks that both cargo-packager and the Microsoft Store packaging script include the notice files. Review renamed files, artwork and other non-Rust changes by hand. Check new dependency licenses before updating the allowlist.

## Build a distribution

Use cargo-about (tested with 0.9.3), Python 3.11+ and Bash. Git Bash is suitable on Windows. Run these commands in the same checkout used to build the binary.

```sh
cargo fetch --locked
bash scripts/generate_license_file.sh
```

The generator uses the locked workspace with all features. It writes a plain-text inventory to `THIRD-PARTY-LICENSES`. This generated file is intentionally excluded from Git. The inventory can include build tools and platform-specific dependencies that are absent from a particular binary.

| Material | Source of attribution |
| --- | --- |
| Rust dependencies, including Fulgur Common | Cargo metadata, upstream license files and [cargo-about configuration](../licenses/about.toml) |
| Lucide and Feather icons | [ISC and MIT](../licenses/lucide.txt) |
| File type icons | [Seti UI, MIT](../licenses/seti-ui.txt) |
| Themes | [Bundled theme JSON](../src/themes) with authors and source links, imported from GPUI Kit |
| Mermaid-compatible renderer and related libraries | Merman notices and license files from the locked crates |
| KaTeX fonts | Font notice and Open Font License in the locked ratex-katex-fonts crate |

The generated inventory lists exact source archive URLs for the unmodified [MPL-2.0](https://www.mozilla.org/en-US/MPL/2.0/) crates. The corresponding hashes are in [Cargo.lock](../Cargo.lock). If a covered file is patched locally, make the actual modified source available and update the generator before distributing it.

Include **LICENCE**, **NOTICE** and **THIRD-PARTY-LICENSES** with every binary. Compare them with the files in the final package. The macOS and Windows installer scripts generate the inventory. For MSIX, generate it before running [windows-store.ps1](../scripts/windows-store.ps1). A plain `cargo build` produces an executable only.

## 배포 시 확인 사항

Fulgur 원문과 변경 고지를 보존하세요. 위 명령으로 고지를 검사하고 배포할 소스에서 라이선스 목록을 생성하세요. 최종 앱과 설치본에 **LICENCE**, **NOTICE**, **THIRD-PARTY-LICENSES**가 모두 포함되고 내용이 일치하는지 확인하세요. MPL 적용 파일을 직접 수정했다면 수정한 소스와 입수 방법을 함께 제공하세요. 스토어 서명 파일과 인증정보는 저장소에 넣지 마세요.
