#!/usr/bin/env bash
# Release preflight: read-only checks to run before starting a release
# (tagging vX.Y.Z or running the Release workflow). Changes nothing locally
# or on GitHub. docs/RELEASING.md describes the release process.
#
#   scripts/check-release.sh
#
# Checks, in order:
#   1. package.json, tauri.conf.json and the Cargo workspace agree on the
#      version (scripts/release-version.sh).
#   2. docs/CHANGELOG.md has a section for that version (its text becomes
#      the release notes).
#   3. The working tree is clean.
#   4. The workflows GitHub runs (.github/workflows) are the ones kept in
#      release/workflows; prints which differ. scripts/wizard-install-workflows.sh
#      installs them.
#   5. The tag vX.Y.Z: whether it exists on origin, and where it points.
#   6. GitHub releases for vX.Y.Z (needs gh with read access): fails if one is
#      already published; lists drafts (the workflow reuses one draft).
#
# Exit status: 0 when nothing failed (warnings allowed), 1 otherwise.
# Portable to macOS's bash 3.2.
set -uo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root" || exit 1

failures=0
warnings=0
ok()   { printf '  ok    %s\n' "$1"; }
warn() { printf '  WARN  %s\n' "$1"; warnings=$((warnings + 1)); }
fail() { printf '  FAIL  %s\n' "$1"; failures=$((failures + 1)); }
info() { printf '        %s\n' "$1"; }
section() { printf '\n%s\n' "$1"; }

section "1. Version"
if out="$(scripts/release-version.sh 2>&1)"; then
  version="$out"
  ok "package.json, tauri.conf.json and Cargo.toml all say $version"
else
  fail "$out"
  version=""
fi
tag="v${version}"

section "2. Changelog"
if [ -n "$version" ]; then
  if notes="$(scripts/release-notes.sh "$version" 2>/dev/null)"; then
    ok "docs/CHANGELOG.md has a '## [$version]' section ($(printf '%s\n' "$notes" | wc -l | tr -d ' ') lines; it becomes the release notes)"
  else
    fail "docs/CHANGELOG.md has no '## [$version]' section: add one (under [Unreleased] goes into it) before releasing"
  fi
else
  warn "skipped: no version"
fi

section "3. Working tree"
if [ -n "$(git status --porcelain 2>/dev/null)" ]; then
  fail "the working tree has uncommitted changes (git status)"
else
  ok "clean"
fi
branch="$(git rev-parse --abbrev-ref HEAD 2>/dev/null || echo '?')"
head_sha="$(git rev-parse HEAD 2>/dev/null || echo '?')"
info "on $branch at ${head_sha}"

section "4. Workflows (.github/workflows against release/workflows)"
differ=0
for src in release/workflows/*.yml; do
  [ -e "$src" ] || continue
  name="$(basename "$src")"
  dest=".github/workflows/$name"
  if [ ! -e "$dest" ]; then
    fail "$dest is missing (release/workflows/$name is not installed)"
    differ=1
  elif ! cmp -s "$src" "$dest"; then
    fail "$dest differs from release/workflows/$name"
    differ=1
  else
    ok "$dest is installed"
  fi
done
for dest in .github/workflows/*.yml; do
  [ -e "$dest" ] || continue
  name="$(basename "$dest")"
  [ -e "release/workflows/$name" ] || info "$dest has no copy in release/workflows (not managed there)"
done
if [ "$differ" = 1 ]; then
  info "Install them from a machine that can push workflow files:"
  info "  scripts/wizard-install-workflows.sh"
  info "See the differences with: diff -ru .github/workflows release/workflows"
fi

section "5. Tag $tag"
if [ -z "$version" ]; then
  warn "skipped: no version"
elif remote_tag="$(git ls-remote --tags origin "refs/tags/$tag" "refs/tags/$tag^{}" 2>/dev/null)"; then
  if [ -z "$remote_tag" ]; then
    ok "$tag does not exist on origin yet (publishing the release creates it at the commit built)"
  else
    # An annotated tag lists the tag object and, with ^{}, the commit.
    tag_commit="$(printf '%s\n' "$remote_tag" | awk '/\^\{\}$/ { print $1 }')"
    [ -n "$tag_commit" ] || tag_commit="$(printf '%s\n' "$remote_tag" | awk 'NR == 1 { print $1 }')"
    info "$tag exists on origin at $tag_commit"
    if [ "$tag_commit" = "$head_sha" ]; then
      ok "it points at HEAD"
    else
      warn "it does not point at HEAD: the workflow builds the tag's commit, not this checkout"
    fi
  fi
else
  warn "could not reach origin to look for $tag"
fi

section "6. GitHub releases for $tag"
if [ -z "$version" ]; then
  warn "skipped: no version"
elif ! command -v gh >/dev/null 2>&1; then
  warn "skipped: gh is not installed (https://cli.github.com)"
elif releases="$(gh api --paginate 'repos/{owner}/{repo}/releases?per_page=100' \
    --jq ".[] | select(.tag_name == \"$tag\") | [.id, (if .draft then \"draft\" else \"published\" end), .created_at, .target_commitish, (.assets | length)] | @tsv" 2>/dev/null)"; then
  if [ -z "$releases" ]; then
    ok "no release for $tag yet (the workflow creates a draft)"
  else
    published=0
    drafts=0
    while IFS="$(printf '\t')" read -r id state created target assets; do
      [ -n "$id" ] || continue
      info "release $id: $state, created $created, target $target, $assets asset(s)"
      if [ "$state" = "published" ]; then published=$((published + 1)); else drafts=$((drafts + 1)); fi
    done <<EOF
$releases
EOF
    if [ "$published" -gt 0 ]; then
      fail "$tag is already published: bump the version for a new release"
    fi
    if [ "$drafts" -gt 1 ]; then
      warn "$drafts drafts for $tag: the workflow reuses the newest; delete the others (scripts/wizard-install-workflows.sh offers to)"
    elif [ "$drafts" = 1 ]; then
      ok "one draft for $tag: the workflow reuses it and clears its assets"
    fi
  fi
else
  warn "could not list releases with gh (signed in? gh auth login)"
fi

printf '\n'
if [ "$failures" -gt 0 ]; then
  printf 'Not ready: %s failure(s), %s warning(s).\n' "$failures" "$warnings"
  exit 1
fi
printf 'Ready to release %s (%s warning(s)). Next: push the tag %s, or run the Release workflow.\n' "$tag" "$warnings" "$tag"
