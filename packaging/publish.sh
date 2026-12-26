#!/usr/bin/env bash
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
version="${1:?give the version the file belongs to, for example 1.0.0}"
platform="${2:?give the platform: macos, windows or linux, --remove to take the version out of both lists, or --show to print releases.json (--show trial prints releases-trial.json)}"
file=""
lists=(releases.json releases-trial.json)
if [ "$platform" != --remove ] && [ "$platform" != --show ]; then
  file="${3:?give the file to publish}"
  case "$platform" in
    macos | windows | linux) ;;
    *) echo "error: the platform is macos, windows or linux, not $platform" >&2; exit 1 ;;
  esac
  [ -f "$file" ] || { echo "error: $file is not there" >&2; exit 1; }
  case "$(basename "$file")" in
    klad-trial-*) lists=(releases-trial.json) ;;
    *trial*) echo "error: $file looks like a trial, but a trial's name starts with klad-trial-" >&2; exit 1 ;;
    klad-*) lists=(releases.json) ;;
    *) echo "error: a file to publish is named klad-... or klad-trial-..., not $(basename "$file")" >&2; exit 1 ;;
  esac
elif [ "$platform" = --show ]; then
  case "${3:-full}" in
    full) lists=(releases.json) ;;
    trial) lists=(releases-trial.json) ;;
    *) echo "error: --show takes full or trial, not $3" >&2; exit 1 ;;
  esac
fi
for setting in R2_ACCOUNT_ID R2_BUCKET R2_ACCESS_KEY_ID R2_SECRET_ACCESS_KEY; do
  if [ -z "${!setting:-}" ] && command -v security >/dev/null; then
    kept="$(security find-generic-password -s klad-r2 -a "$setting" -w 2>/dev/null || true)"
    [ -z "$kept" ] || export "$setting=$kept"
  fi
  if [ -z "${!setting:-}" ]; then
    echo "error: $setting is not set; export it, or keep it in the keychain once with: security add-generic-password -s klad-r2 -a $setting -w" >&2
    exit 1
  fi
done
endpoint="${R2_ENDPOINT:-https://$R2_ACCOUNT_ID.r2.cloudflarestorage.com}"
region="${R2_REGION:-auto}"
case "$(uname -s)" in
  MINGW* | MSYS* | CYGWIN*) python=python ;;
  *) python=python3 ;;
esac
hash() {
  if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1
}
work="$(mktemp -d)"
trap 'rm -f "$work/answer" "$work/headers" "$work/listed.json" "$work/shelf.json" "$work/notes.md"; rmdir "$work"' EXIT
r2() {
  printf 'user = "%s:%s"\n' "$R2_ACCESS_KEY_ID" "$R2_SECRET_ACCESS_KEY" |
    curl --config - --silent --show-error --aws-sigv4 "aws:amz:$region:s3" "$@"
}
put() {
  local from="$1" key="$2" type="$3"
  shift 3
  r2 --output "$work/answer" --write-out '%{http_code}' --request PUT \
    --header "x-amz-content-sha256: $(hash "$from")" --header "content-type: $type" "$@" \
    --upload-file "$from" "$endpoint/$R2_BUCKET/$key"
}

upload() {
  name="$(basename "$file")"
  key="$version/$name"
  size="$(wc -c <"$file" | tr -d ' ')"
  sha256="$(hash "$file")"
  case "$name" in
    *.dmg) type=application/x-apple-diskimage ;;
    *.exe) type=application/vnd.microsoft.portable-executable ;;
    *.zip) type=application/zip ;;
    *.gz) type=application/gzip ;;
    *) type=application/octet-stream ;;
  esac
  signature=""
  if [ "$platform" = macos ] && [[ "$version" != *-* ]]; then
    sign_update="${SPARKLE_SIGN_UPDATE:-}"
    [ -n "$sign_update" ] || sign_update="$(bash "$here/macos/sparkle.sh")/bin/sign_update"
    signed="$("$sign_update" "$file")" || { echo "error: $name could not be signed with the update key; just update-key makes one" >&2; exit 1; }
    signature="$(printf '%s' "$signed" | sed -n 's/.*sparkle:edSignature="\([^"]*\)".*/\1/p')"
    [ -n "$signature" ] || { echo "error: sign_update gave no signature for $name: $signed" >&2; exit 1; }
    echo "signed $name with the update key"
  fi
  echo "uploading $name ($size bytes) to $R2_BUCKET as $key"
  status="$(put "$file" "$key" "$type")"
  [ "$status" = 200 ] || { echo "error: the bucket answered $status to $key: $(cat "$work/answer")" >&2; exit 1; }

  if [[ "$version" == *-* ]]; then
    echo "$version is a pre-release, so ${lists[0]} stays as it is; the file is at $key"
    exit 0
  fi
  bash "$here/notes.sh" "$version" >"$work/notes.md"
}

empty=e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855
change() {
  local list="$1" attempt condition
  for attempt in 1 2 3 4 5; do
    status="$(r2 --output "$work/listed.json" --dump-header "$work/headers" --write-out '%{http_code}' \
      --header "x-amz-content-sha256: $empty" "$endpoint/$R2_BUCKET/$list")"
    case "$status" in
      200)
        [ "$platform" != --show ] || { cat "$work/listed.json"; return 0; }
        etag="$(tr -d '\r' <"$work/headers" | sed -n 's/^[Ee][Tt][Aa][Gg]: *//p' | tail -1)"
        condition=(--header "if-match: $etag")
        ;;
      404)
        [ "$platform" != --show ] || { echo '{"releases": []}'; return 0; }
        [ -n "$file" ] || { echo "the bucket has no $list, so nothing there lists $version"; return 0; }
        echo '{"releases": []}' >"$work/listed.json"
        condition=(--header "if-none-match: *")
        ;;
      *)
        echo "error: the bucket answered $status to $list: $(cat "$work/listed.json")" >&2
        return 1
        ;;
    esac
    if [ -z "$file" ]; then
      "$python" "$here/releases.py" remove "$work/listed.json" "$version" >"$work/shelf.json" || {
        [ "$?" = 3 ] || return 1
        echo "$list does not list $version; nothing to take out"
        return 0
      }
    else
      "$python" "$here/releases.py" "$work/listed.json" "$version" "$platform" "$name" "$key" "$size" "$sha256" "$signature" "$work/notes.md" >"$work/shelf.json" || return 1
    fi
    status="$(put "$work/shelf.json" "$list" application/json "${condition[@]}")"
    case "$status" in
      200)
        if [ -z "$file" ]; then
          echo "$list no longer lists $version; its files stay in the bucket under $version/ until you delete them there"
        else
          echo "$list lists $key under $version"
        fi
        return 0
        ;;
      412) echo "$list changed while it was read (try $attempt); reading it again" ;;
      *)
        echo "error: the bucket answered $status to $list: $(cat "$work/answer")" >&2
        return 1
        ;;
    esac
  done
  echo "error: $list kept changing; run this again" >&2
  return 1
}

[ -z "$file" ] || upload
failed=0
for list in "${lists[@]}"; do
  change "$list" || failed=1
done
exit "$failed"
