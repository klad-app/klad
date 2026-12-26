#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
mode="${1:-run}"
step="the checks before the start"
finished=0
came_from=""
scratch=""

die() { echo "error: $*" >&2; exit 1; }
begin() { step="$1"; echo; echo "==> $(date '+%H:%M') $1"; }
notify() {
  osascript -e 'on run argv' -e 'display notification (item 2 of argv) with title (item 1 of argv) sound name "Glass"' -e 'end run' "$1" "$2" >/dev/null 2>&1 || true
}

leave() {
  local status=$?
  if [ -n "$came_from" ] && [ "$(git symbolic-ref --quiet --short HEAD || true)" != "$came_from" ]; then
    git switch --quiet "$came_from" || echo "note: could not go back to $came_from; git switch $came_from does" >&2
  fi
  [ -z "$scratch" ] || { rm -f "$scratch/probe"; rmdir "$scratch" 2>/dev/null || true; }
  if [ "$finished" = 0 ] && [ "$status" != 0 ] && [ "$mode" = run ]; then
    echo
    echo "Stopped at: $step"
    echo "Fix it and run just release again: it goes on from there."
    notify "klad release stopped" "At: $step"
  fi
  exit "$status"
}

runs() {
  gh run list -R "$slug" --commit "$1" --event "$2" --limit 50 --json workflowName,status,conclusion,databaseId \
    --jq '.[] | [.workflowName, .status, (if .conclusion == "" then "none" else .conclusion end), (.databaseId | tostring)] | @tsv'
}

wait_for() {
  local commit="$1" event="$2" name found status conclusion id until said=""
  shift 2
  until=$((SECONDS + ${KLAD_RELEASE_WAIT:-7200}))
  for name in "$@"; do
    while :; do
      found="$(runs "$commit" "$event" 2>/dev/null | awk -F '\t' -v n="$name" '$1 == n {print; exit}' || true)"
      IFS=$'\t' read -r _ status conclusion id <<<"$found" || true
      if [ "${status:-}" = completed ]; then
        [ "$conclusion" = success ] || die "$name ended with $conclusion on GitHub: https://github.com/$slug/actions/runs/$id
If it was a hiccup, start it again with: gh run rerun $id --failed -R $slug"
        echo "$name passed on GitHub"
        break
      fi
      [ "$SECONDS" -lt "$until" ] || die "$name is still not done on GitHub after two hours: https://github.com/$slug/actions"
      [ "$said" = "$name" ] || echo "waiting for $name on GitHub"
      said="$name"
      sleep "${KLAD_RELEASE_POLL:-30}"
    done
  done
}

shelf() {
  bash packaging/publish.sh "$version" --show "$1" | python3 -c '
import json, sys
for release in json.load(sys.stdin).get("releases", []):
    if release.get("version") == sys.argv[1]:
        for file in release.get("files", []):
            print(file["platform"], file["sha256"])
' "$version"
}

tested() {
  local tree
  tree="$(git rev-parse 'HEAD^{tree}')"
  if [ "$(cat "$state/tested" 2>/dev/null || true)" = "$tree" ]; then
    echo "this code already passed just test and just lint here"
    return
  fi
  just lint
  just test
  clean
  echo "$tree" >"$state/tested"
}

clean() {
  local left
  left="$(git status --porcelain)"
  [ -z "$left" ] || die "there are changes that are not committed:
$left"
}

secret() {
  local value
  value="$(printenv "$2" || true)"
  [ -n "$value" ] || value="$(security find-generic-password -s "$1" -a "$2" -w 2>/dev/null || true)"
  [ -n "$value" ]
}

preflight() {
  local tool name key identity permission sparkle notes
  [ "$(uname -s)" = Darwin ] || die "a release is built and signed on a Mac"
  for tool in gh just cargo python3 xcrun; do
    command -v "$tool" >/dev/null || die "$tool is not installed (brew install $tool)"
  done
  [ "${KLAD_SITE:-https://klad.studio}" = https://klad.studio ] || die "KLAD_SITE is $KLAD_SITE; a release is for https://klad.studio"
  unset KLAD KLAD_EDITION KLAD_SYNTHETIC KLAD_SIGN KLAD_DMG KLAD_MAC_TARGETS
  clean

  echo "git and GitHub"
  slug="$(git remote get-url origin | sed -E 's#\.git$##; s#.*[:/]([^/]+/[^/]+)$#\1#')"
  git fetch --quiet --tags origin || die "git cannot reach origin"
  gh auth status >/dev/null 2>&1 || die "gh is not signed in: gh auth login"
  permission="$(gh repo view "$slug" --json viewerPermission --jq .viewerPermission)"
  case "$permission" in
    ADMIN | MAINTAIN | WRITE) ;;
    *) die "the account gh uses may not merge in $slug ($permission): gh auth login with the one that may" ;;
  esac
  windows="$(gh variable get WINDOWS_RELEASE -R "$slug" 2>/dev/null || true)"

  echo "the version"
  version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
  tag="v$version"
  branch="$(git symbolic-ref --quiet --short HEAD || true)"
  [ -n "$branch" ] || die "check out main or the branch to release"
  cargo metadata --locked --format-version 1 >/dev/null 2>&1 || die "Cargo.lock does not match Cargo.toml: run just compile and commit Cargo.lock"
  notes="$(bash packaging/notes.sh "$version")"
  [ "$notes" != "klad $version" ] || die "CHANGELOG.md has no section for $version"
  tagged="$(git ls-remote origin "refs/tags/$tag" | cut -f1)"
  if [ -n "$tagged" ] && gh release view "$tag" -R "$slug" >/dev/null 2>&1; then
    die "klad $version is already out; just bump raises the version, then add its section to CHANGELOG.md and commit"
  fi
  merged=0
  if git merge-base --is-ancestor HEAD origin/main; then
    merged=1
  elif [ "$branch" = main ]; then
    die "main here has commits that are not on GitHub; put them on a branch"
  elif [ -n "$tagged" ]; then
    die "$tag is on GitHub already, but this branch is not merged: just bump raises the version"
  elif ! git merge-base --is-ancestor origin/main HEAD; then
    die "$branch is behind main: git merge origin/main, then run this again"
  else
    git push --quiet --dry-run origin "HEAD:refs/heads/$branch" || die "git cannot push $branch"
  fi

  echo "the keychain (choose Always Allow when macOS asks)"
  scratch="$(mktemp -d)"
  identity="$(bash packaging/macos/sign.sh identity)"
  [ -n "$identity" ] || die "no Developer ID Application certificate in the keychain"
  cp /usr/bin/true "$scratch/probe"
  codesign --force --timestamp --sign "$identity" "$scratch/probe" 2>/dev/null || die "codesign cannot sign with $identity"
  if [ -z "${APPLE_API_KEY_P8:-}" ]; then
    xcrun notarytool history --keychain-profile "${NOTARY_PROFILE:-klad-notary}" >/dev/null || die "Apple's notary service does not accept the profile ${NOTARY_PROFILE:-klad-notary}"
  fi
  sparkle="$(bash packaging/macos/sparkle.sh)"
  "$sparkle/bin/sign_update" "$scratch/probe" >/dev/null || die "the update key is not in the keychain: just update-key"
  for name in R2_ACCOUNT_ID R2_BUCKET R2_ACCESS_KEY_ID R2_SECRET_ACCESS_KEY; do
    secret klad-r2 "$name" || die "$name is not in the keychain: security add-generic-password -s klad-r2 -a $name -w"
  done
  shelf full >/dev/null && shelf trial >/dev/null || die "the bucket cannot be read"
  key="${KLAD_POSTHOG_TOKEN-unset}"
  if [ "$key" = unset ]; then
    secret klad-desktop KLAD_POSTHOG_TOKEN || die "the diagnostics token is not in the keychain, so the app would send no error reports: security add-generic-password -s klad-desktop -a KLAD_POSTHOG_TOKEN -w (or KLAD_POSTHOG_TOKEN=off just release)"
  fi
  osascript -e 'tell application "Finder" to get name' >/dev/null 2>&1 || die "Terminal may not control Finder, which lays out the disk image: System Settings > Privacy & Security > Automation"
}

confirm() {
  local answer
  echo
  echo "klad $version"
  echo
  bash packaging/notes.sh "$version" | sed 's/^/  /'
  echo
  echo "This will, without asking again:"
  [ "$merged" = 1 ] || echo "  - push $branch, open its pull request and merge it into main"
  echo "  - test, build, sign and notarise the Mac app and its trial"
  echo "  - put both on klad.studio, where people's klad offers its own edition as an update"
  echo "  - push the tag $tag, which releases the notes on GitHub$([ "$windows" != yes ] || echo " and the Windows version and its trial")"
  echo
  printf 'Type %s to start: ' "$version"
  read -r answer </dev/tty
  if [ "$answer" != "$version" ]; then
    finished=1
    die "that is not $version, so nothing was done"
  fi
}

merge() {
  local head pull try
  head="$(git rev-parse HEAD)"
  begin "Pushing $branch and opening its pull request"
  git push --quiet origin "HEAD:refs/heads/$branch"
  pull="$(gh pr list -R "$slug" --head "$branch" --base main --state open --json number --jq '.[0].number // empty')"
  if [ -z "$pull" ]; then
    bash packaging/notes.sh "$version" | gh pr create -R "$slug" --head "$branch" --base main --title "klad $version" --body-file -
    pull="$(gh pr list -R "$slug" --head "$branch" --base main --state open --json number --jq '.[0].number // empty')"
  fi
  [ -n "$pull" ] || die "GitHub shows no open pull request for $branch"
  begin "Testing on this Mac"
  tested
  begin "Checking pull request $pull on GitHub"
  wait_for "$head" pull_request check
  begin "Merging pull request $pull"
  for try in 1 2 3; do
    gh pr merge "$pull" -R "$slug" --merge --match-head-commit "$head" && break
    [ "$try" -lt 3 ] || die "GitHub did not merge it: https://github.com/$slug/pull/$pull"
    sleep "${KLAD_RELEASE_POLL:-30}"
  done
  git fetch --quiet --tags origin
  git merge-base --is-ancestor "$head" origin/main || die "main on GitHub does not have $branch yet; run this again in a minute"
}

settle() {
  commit="${tagged:-$(git rev-parse origin/main)}"
  if [ "$(git rev-parse HEAD)" != "$commit" ]; then
    came_from="$branch"
    git switch --quiet --detach "$commit"
  fi
  [ "$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)" = "$version" ] || die "main is no longer at $version"
}

image() {
  echo "$root/dist/$(bash packaging/edition.sh "$1")-$version-macos.dmg"
}

build() {
  local dmg built="$state/built-$1"
  dmg="$(image "$1")"
  if [ -f "$dmg" ] && [ "$(cat "$built" 2>/dev/null || true)" = "$commit $(shasum -a 256 "$dmg" | cut -d' ' -f1)" ]; then
    echo "$dmg is already built from this commit"
  else
    just app "$1"
    xcrun stapler validate "$dmg" >/dev/null || die "$dmg is not notarised"
    clean
    echo "$commit $(shasum -a 256 "$dmg" | cut -d' ' -f1)" >"$built"
  fi
}

publish() {
  if shelf "$1" | grep -qx "macos $(shasum -a 256 "$(image "$1")" | cut -d' ' -f1)"; then
    echo "klad.studio already has this disk image"
  else
    just publish "$version" "$1"
  fi
}

listed() {
  shelf "$1" | grep "^$2 " >/dev/null || die "klad.studio has no $2 file of $version for the $1 edition"
}

put_tag() {
  if git rev-parse --quiet --verify "refs/tags/$tag" >/dev/null; then
    [ "$(git rev-parse "$tag^{commit}")" = "$commit" ] || die "$tag here points at another commit; git tag -d $tag takes it away"
  else
    git tag "$tag" "$commit"
  fi
  git push --quiet origin "refs/tags/$tag"
}

main() {
  case "$mode" in run | check) ;; *) die "just release, or just release check" ;; esac
  trap leave EXIT
  begin "Checking everything a release needs"
  preflight
  if [ "$mode" = check ]; then
    echo
    echo "klad $version is ready: just release"
    finished=1
    exit 0
  fi
  confirm
  state="$root/dist/release-$version"
  mkdir -p "$state"
  exec > >(tee -a "$state/release.log") 2>&1
  caffeinate -i -s -w $$ &

  [ "$merged" = 1 ] || merge
  settle
  if [ -z "$tagged" ]; then
    begin "Testing on this Mac"
    tested
    begin "Building the Mac app"
    build full
    begin "Building the Mac trial"
    build trial
    begin "Waiting for the tests of main on GitHub"
    wait_for "$commit" push check build
    begin "Putting the Mac trial on klad.studio"
    publish trial
    begin "Putting the Mac app on klad.studio"
    publish full
    begin "Tagging $tag"
    put_tag
  fi
  begin "Waiting for the release on GitHub"
  wait_for "$commit" push release
  gh release view "$tag" -R "$slug" >/dev/null || die "GitHub has no release $tag"
  for edition in full trial; do
    listed "$edition" macos
    [ "$windows" != yes ] || listed "$edition" windows
  done

  finished=1
  begin "klad $version is out"
  echo "https://github.com/$slug/releases/tag/$tag"
  echo "Left to do by hand: redeploy klad.studio, so its changelog and guides follow."
  notify "klad $version is out" "Redeploy klad.studio to finish"
}

main
exit
