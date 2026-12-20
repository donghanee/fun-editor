"""Check upstream attribution and packaging without accessing the network."""

from pathlib import Path
import re
import subprocess
import tomllib

UPSTREAM = "50910d90d9d023749b3ce5123ad1834139c34c6e"
ROOT = Path(__file__).resolve().parents[1]


def git(*args):
    return subprocess.check_output(["git", *args], cwd=ROOT)


def main():
    if git("show", f"{UPSTREAM}:LICENCE") != (ROOT / "LICENCE").read_bytes():
        raise SystemExit("Restore the original Fulgur LICENCE.")
    if UPSTREAM not in (ROOT / "NOTICE").read_text(encoding="utf-8"):
        raise SystemExit("NOTICE is missing the pinned upstream revision.")

    # Compare trees directly. A source snapshot need not share the upstream history.
    changed = git("diff", "--diff-filter=M", "--name-only", "-z", UPSTREAM, "--", "*.rs")
    files = [name.decode() for name in changed.split(b"\0") if name]
    missing = []
    for path in files:
        start = (ROOT / path).read_text(encoding="utf-8")[:250]
        if not re.search(r"^// Modified for Fun(?:iz)? Editor\.", start, re.MULTILINE):
            missing.append(path)
    if missing:
        raise SystemExit("Add a Fun Editor change notice to\n" + "\n".join(missing))

    package = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["package"]
    resources = package["metadata"]["packager"]["resources"]
    store = (ROOT / "scripts/windows-store.ps1").read_text(encoding="utf-8")
    for name in ("LICENCE", "NOTICE", "THIRD-PARTY-LICENSES"):
        if name not in resources or f"'{name}'" not in store:
            raise SystemExit(f"Restore {name} in the desktop and Store packages.")
    print(f"Original license preserved. Checked {len(files)} modified Rust files and package notices.")


if __name__ == "__main__":
    main()
