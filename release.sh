#!/bin/sh
# Publish a kagami release from the binaries build-all.sh put in target/dist/.
#
# Usage: ./release.sh <version>
#
# Expects Cargo.toml already at <version> (cargo set-version) and a "## [<version>]"
# section in CHANGELOG.md. Commits a version bump if there is one, branches
# release/v<version>, tags v<version>, pushes, publishes the GitHub release with the
# changelog section as its notes, checks the published assets against SHA256SUMS, and
# prints the Homebrew formula values. The release process is docs/spec/release.md.
set -eu

if [ $# -ne 1 ]; then
  echo "Usage: ./release.sh <version>" >&2
  exit 1
fi

VERSION="${1#v}"
TAG="v$VERSION"
BRANCH="release/$TAG"
REPO=chakrit/kagami
DIST=target/dist
FORMULA_TARGETS="aarch64-apple-darwin x86_64-apple-darwin
aarch64-unknown-linux-musl x86_64-unknown-linux-musl"

fail() {
  echo "Error: $1" >&2
  exit 1
}

[ "$(git branch --show-current)" = main ] || fail "not on main."
grep -qx "version = \"$VERSION\"" Cargo.toml || fail "Cargo.toml is not at $VERSION."
! git rev-parse -q --verify "refs/tags/$TAG" >/dev/null || fail "tag $TAG exists."
other_changes=$(git status --porcelain --untracked-files=no | grep -v -e ' Cargo.toml$' -e ' Cargo.lock$' || true)
[ -z "$other_changes" ] || fail "uncommitted changes besides the version bump: $other_changes"
grep -q "^## \[$VERSION\]" CHANGELOG.md || fail "CHANGELOG.md has no [$VERSION] section."
(cd "$DIST" && shasum -a 256 -c SHA256SUMS) || fail "$DIST does not match its SHA256SUMS."

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
sed -n "/^## \[$VERSION\]/,/^## \[/{/^## \[/!p;}" CHANGELOG.md > "$WORK/notes.md"

git add Cargo.toml Cargo.lock
git diff --cached --quiet || git commit -m "release: $TAG"
git branch "$BRANCH"
git tag -a "$TAG" -m "$TAG" "$BRANCH"
git push gh main "$BRANCH" "$TAG"

gh release create "$TAG" --repo "$REPO" --title "kagami $TAG" \
  --notes-file "$WORK/notes.md" "$DIST"/kagami-* "$DIST/SHA256SUMS"

mkdir "$WORK/published"
gh release download "$TAG" --repo "$REPO" --dir "$WORK/published"
cmp "$WORK/published/SHA256SUMS" "$DIST/SHA256SUMS" || fail "published SHA256SUMS differs from the built one."
(cd "$WORK/published" && shasum -a 256 -c SHA256SUMS) || fail "published assets do not match SHA256SUMS."

echo
echo "Released: https://github.com/$REPO/releases/tag/$TAG"
echo "Formula values for chakrit/homebrew-tap, Formula/kagami.rb:"
echo "  version \"$VERSION\""
for target in $FORMULA_TARGETS; do
  sha=$(grep " kagami-$target\$" "$DIST/SHA256SUMS" | cut -d' ' -f1)
  echo "  $target"
  echo "    url \"https://github.com/$REPO/releases/download/$TAG/kagami-$target\""
  echo "    sha256 \"$sha\""
done
