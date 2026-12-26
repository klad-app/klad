#!/usr/bin/env bash
set -euo pipefail
edition="${1:?give the edition, full or trial}"
klad="${2:-}"
case "$edition" in
  full) name=klad ;;
  trial) name=klad-trial ;;
  *) echo "error: the edition is full or trial, not $edition" >&2; exit 1 ;;
esac
if [ -n "$klad" ]; then
  said="$("$klad" trial --json | tr -d ' \r\n' | sed -n 's/.*"edition":"\([a-z]*\)".*/\1/p')"
  [ "$said" = "$edition" ] || { echo "error: $klad says its edition is ${said:-unknown}, not $edition" >&2; exit 1; }
fi
echo "$name"
