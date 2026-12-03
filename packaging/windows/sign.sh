#!/usr/bin/env bash
set -euo pipefail
[ "$#" -gt 0 ] || { echo "usage: sign.sh <file>...; signs with Azure Artifact Signing as the identity az is logged in with, which needs the Artifact Signing Certificate Profile Signer role" >&2; exit 1; }
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
tools="${KLAD_SIGN_TOOLS:-$(cygpath -u "${RUNNER_TEMP:-$root/target}")/klad-sign}"
endpoint="${KLAD_SIGN_ENDPOINT:-https://neu.codesigning.azure.net}"
account="${KLAD_SIGN_ACCOUNT:-indicode-signing}"
profile="${KLAD_SIGN_PROFILE:-indicode}"
buildtools=10.0.28000.2957
buildtools_sha=b7163fc6f636172726d0985963e4f7f11c41afe1c7fdfe78f8051877360ed696
client=1.0.146
client_sha=7761e5d8f31e54b764da21d33cd8b0a2940e1b05526c7dfcb5e94b0431426f70
signtool="$tools/buildtools/bin/10.0.28000.0/x64/signtool.exe"
dlib="$tools/client/bin/x64/Azure.CodeSigning.Dlib.dll"
metadata="$tools/metadata.json"

fetch() {
  local id="$1" version="$2" sha="$3" into="$4"
  local package="$tools/$id.$version.zip"
  curl -fsSL --retry 3 -o "$package" "https://api.nuget.org/v3-flatcontainer/$id/$version/$id.$version.nupkg"
  echo "$sha  $package" | sha256sum -c --quiet - || { echo "error: $id $version does not have the checksum sign.sh pins" >&2; exit 1; }
  powershell -NoProfile -Command "Expand-Archive -Force -Path '$(cygpath -w "$package")' -DestinationPath '$(cygpath -w "$into")'"
}

if [ ! -f "$tools/ready-$buildtools-$client" ]; then
  mkdir -p "$tools"
  fetch microsoft.windows.sdk.buildtools "$buildtools" "$buildtools_sha" "$tools/buildtools"
  fetch microsoft.artifactsigning.client "$client" "$client_sha" "$tools/client"
  touch "$tools/ready-$buildtools-$client"
fi

cat > "$metadata" <<EOF
{
  "Endpoint": "$endpoint",
  "CodeSigningAccountName": "$account",
  "CertificateProfileName": "$profile",
  "CorrelationId": "klad ${VERSION:-local} ${GITHUB_RUN_ID:-}",
  "ExcludeCredentials": [
    "ManagedIdentityCredential",
    "WorkloadIdentityCredential",
    "SharedTokenCacheCredential",
    "VisualStudioCredential",
    "VisualStudioCodeCredential",
    "AzurePowerShellCredential",
    "AzureDeveloperCliCredential",
    "InteractiveBrowserCredential"
  ]
}
EOF

for file in "$@"; do
  path="$(cygpath -u "$file")"
  [ -f "$path" ] || { echo "error: nothing to sign at $file" >&2; exit 1; }
  windows="$(cygpath -w "$path")"
  MSYS_NO_PATHCONV=1 "$signtool" sign /fd SHA256 /tr http://timestamp.acs.microsoft.com /td SHA256 /dlib "$(cygpath -w "$dlib")" /dmdf "$(cygpath -w "$metadata")" "$windows"
  MSYS_NO_PATHCONV=1 "$signtool" verify /pa "$windows"
done
