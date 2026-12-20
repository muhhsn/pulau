#!/usr/bin/env bash
# Mengganti USERNAME pada app id dengan username GitHub kamu.
# Jalankan sekali sebelum commit pertama:  bash scripts/set-app-id.sh namakamu
set -euo pipefail
[ $# -eq 1 ] || { echo "pakai: $0 <username-github>"; exit 1; }
U="$1"
cd "$(dirname "$0")/.."
FILES=$(grep -rl "USERNAME" --exclude-dir=target --exclude-dir=.git --exclude=set-app-id.sh .)
for f in $FILES; do sed -i "s/USERNAME/$U/g" "$f"; done
echo "Diganti di:"; echo "$FILES"
