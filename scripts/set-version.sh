#!/usr/bin/env bash
# Set (or check) the one version every published package carries:
#   scripts/set-version.sh 0.2.0     write it everywhere
#   scripts/set-version.sh --check   fail unless every place agrees (CI)
#   scripts/set-version.sh --check v0.2.0   ...and agrees with this tag (release)
set -euo pipefail
cd "$(dirname "$0")/.."

cargo_version() { sed -n '/^\[workspace.package\]/,/^\[/ s/^version = "\(.*\)"/\1/p' Cargo.toml; }

# Every place, as "file: version".
current() {
	echo "Cargo.toml [workspace.package]: $(cargo_version)"
	sed -n 's/^brine-\(core\|test\) = { path = "[^"]*", version = "=\([^"]*\)" }/Cargo.toml brine-\1 dependency: \2/p' Cargo.toml
	echo "packages/vitest/package.json: $(node -p 'require("./packages/vitest/package.json").version')"
	echo "packages/vitest/package-lock.json: $(node -p 'require("./packages/vitest/package-lock.json").version')"
	sed -n "s|^\t\tsdk: 'brine-test/vitest \(.*\)',|packages/vitest/src/index.ts sdk: \1|p" packages/vitest/src/index.ts
	sed -n 's/^const Version = "\(.*\)"/packages\/brine\/brine.go Version: \1/p' packages/brine/brine.go
}

if [ "${1:-}" = --check ]; then
	want="${2:-$(cargo_version)}"
	want="${want#v}"
	lines=$(current)
	echo "$lines"
	[ "$(echo "$lines" | wc -l)" -eq 7 ] || { echo "error: expected 7 version strings; a pattern in $0 no longer matches" >&2; exit 1; }
	if echo "$lines" | grep -v ": $want\$" >&2; then
		echo "error: the lines above are not $want. Run scripts/set-version.sh $want" >&2
		exit 1
	fi
	echo "all at $want"
	exit 0
fi

new="${1:?usage: scripts/set-version.sh <X.Y.Z> | --check [tag]}"
new="${new#v}"
[[ "$new" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]] || { echo "error: $new is not a semver version" >&2; exit 1; }

sed -i.bak "/^\[workspace.package\]/,/^\[/ s/^version = \".*\"/version = \"$new\"/" Cargo.toml
sed -i.bak -E "s/^(brine-(core|test) = \{ path = \"[^\"]*\", version = \")=[^\"]*(\" \})/\1=$new\3/" Cargo.toml
sed -i.bak "s|^\(\t\tsdk: 'brine-test/vitest \).*',|\1$new',|" packages/vitest/src/index.ts
sed -i.bak "s/^const Version = \".*\"/const Version = \"$new\"/" packages/brine/brine.go
rm -f Cargo.toml.bak packages/vitest/src/index.ts.bak packages/brine/brine.go.bak
(cd packages/vitest && npm version "$new" --no-git-tag-version --allow-same-version >/dev/null)
cargo update --workspace --quiet
"$0" --check "$new"
