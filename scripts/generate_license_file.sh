#!/bin/bash
# Modified for Fun Editor. Original Fulgur license and notices apply.
set -euo pipefail

cd "$(dirname "$0")/.."
output=$(mktemp ./THIRD-PARTY-LICENSES.XXXXXX)
trap 'rm -f "$output"' EXIT
cargo about generate licenses/about.hbs -c licenses/about.toml --workspace \
    --locked --all-features --fail -o "$output"

# Include the notices for bundled Mermaid components and KaTeX font files.
python3 - "$output" <<'PY'
import json
import subprocess
import sys
from pathlib import Path

metadata = json.loads(subprocess.check_output(["cargo", "metadata", "--locked", "--all-features", "--format-version", "1"]))
seen = set()
with Path(sys.argv[1]).open("a", encoding="utf-8") as output:
    output.write("""
Mozilla Public License 2.0 source code
The following components are used unmodified. Their source code is available
under the MPL-2.0 at these version-specific archive URLs. Extract with tar -xzf.
https://www.mozilla.org/MPL/2.0/
""")
    for package in sorted(metadata["packages"], key=lambda item: (item["name"], item["version"])):
        if "MPL-2.0" not in (package["license"] or ""):
            continue
        name, version = package["name"], package["version"]
        if package["source"] != "registry+https://github.com/rust-lang/crates.io-index":
            raise SystemExit(f"Add a source location for {name} {version}")
        output.write(f"  {name} {version}  https://static.crates.io/crates/{name}/{name}-{version}.crate\n")

    for package in sorted(metadata["packages"], key=lambda item: item["name"]):
        root = Path(package["manifest_path"]).parent
        if package["name"] == "ratex-katex-fonts":
            paths = [root / "fonts/FONT_NOTICE.txt", root / "fonts/OFL.txt"]
        elif package.get("repository") == "https://github.com/Latias94/merman":
            notice = root / "THIRD_PARTY_NOTICES.md"
            if not notice.is_file():
                continue
            paths = [notice, *sorted(p for p in (root / "THIRD_PARTY_LICENSES").rglob("*") if p.is_file())]
        else:
            continue
        for path in paths:
            content = path.read_text(encoding="utf-8")
            if content not in seen:
                seen.add(content)
                output.write(f"\n{package['name']} / {path.relative_to(root)}\n\n{content}\n")
PY

printf "\n" >> "$output"
cat licenses/lucide.txt licenses/seti-ui.txt >> "$output"
for required in 'Mozilla Public License 2.0 source code' 'https://static.crates.io/crates/cssparser/' \
    'Lucide Icons and Contributors' 'Seti UI file icons' 'FONT_NOTICE.txt' 'THIRD_PARTY_NOTICES.md'; do
    grep -Fq "$required" "$output" || { echo "Missing notice: $required" >&2; exit 1; }
done
chmod 644 "$output"
mv -f "$output" THIRD-PARTY-LICENSES
