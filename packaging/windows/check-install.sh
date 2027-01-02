#!/usr/bin/env bash
set -euo pipefail
[ "$#" -gt 0 ] || { echo "usage: check-install.sh <setup.exe>...; each is installed over the one before it" >&2; exit 1; }
here="$(cd "$(dirname "$0")" && pwd)"
app="$(cygpath -u "$LOCALAPPDATA")/Programs/klad"
on_path() {
  local value
  value="$(MSYS_NO_PATHCONV=1 reg query 'HKCU\Environment' /v Path 2>/dev/null || true)"
  grep -qi 'Programs\\klad' <<<"$value"
}
signed() {
  local status
  status="$(powershell -NoProfile -Command "\$s = Get-AuthenticodeSignature -LiteralPath '$(cygpath -w "$1")'; [string]\$s.Status + ' ' + \$s.SignerCertificate.Subject" | tr -d '\r')"
  echo "$1: $status"
  [[ "$status" == Valid\ * ]] || { echo "error: $1 is not validly signed" >&2; exit 1; }
}
running() {
  local found
  found="$(MSYS_NO_PATHCONV=1 tasklist /FI "IMAGENAME eq klad.exe" 2>/dev/null || true)"
  grep -qi '^klad\.exe' <<<"$found"
}
for setup in "$@"; do
  if [ -e "$app/klad.exe" ]; then
    { sleep 600 | "$app/klad.exe" mcp --root "$(mktemp -d)"; } >/dev/null 2>&1 &
    for _ in $(seq 20); do running && break; sleep 1; done
    running || { echo "error: klad mcp did not start, so installing over a running klad was not tried" >&2; exit 1; }
    echo "an agent's klad mcp is running while $(basename "$setup") installs"
  fi
  edition=full
  [[ "$(basename "$setup")" != klad-trial-* ]] || edition=trial
  set -x
  MSYS_NO_PATHCONV=1 "$setup" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART
  "$app/klad.exe" --version
  bash "$here/../edition.sh" "$edition" "$app/klad.exe"
  test -f "$app/klad-editor.exe"
  test -f "$app/fonts/fonts.json"
  test -d "$app/samples"
  test -f "$app/unins000.exe"
  test ! -e "$app/unins001.exe"
  set +x
  if [ "${KLAD_SIGN:-}" = 1 ]; then
    for file in "$setup" "$app/klad.exe" "$app/klad-editor.exe" "$app/unins000.exe"; do
      signed "$file"
    done
  fi
done
on_path || { echo "error: the installer did not put $app on the PATH" >&2; exit 1; }
MSYS_NO_PATHCONV=1 "$app/unins000.exe" /VERYSILENT /SUPPRESSMSGBOXES
gone() { [ ! -e "$app/klad.exe" ] && [ ! -e "$app/unins000.exe" ] && ! on_path; }
for _ in $(seq 60); do
  gone && break
  sleep 1
done
[ ! -e "$app/klad.exe" ] || { echo "error: klad.exe is still there a minute after the uninstaller" >&2; exit 1; }
[ ! -e "$app/unins000.exe" ] || { echo "error: the uninstaller had not finished a minute later" >&2; exit 1; }
if on_path; then
  echo "error: the uninstaller left $app on the PATH:" >&2
  MSYS_NO_PATHCONV=1 reg query 'HKCU\Environment' /v Path >&2 || true
  exit 1
fi
echo "installed, on the PATH, uninstalled and off the PATH again"
