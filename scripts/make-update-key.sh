#!/bin/bash
# Makes the key openp41ge's updates are signed with, once, and gives it to the Release workflow.
# Tauri's updater installs only an update signed with this key: its public half is in
# apps/openp41ge/tauri.conf.json (plugins.updater.pubkey), its private half and password are the
# GitHub secrets TAURI_SIGNING_PRIVATE_KEY and TAURI_SIGNING_PRIVATE_KEY_PASSWORD. Run it in your own
# terminal, from anywhere:
#
#   bash scripts/make-update-key.sh
#
# It asks for a password for the key (twice, by Tauri), then once more to set the secret. The key is
# kept at ~/.tauri/openp41ge-updates.key: keep it (and the password) safe and backed up, as copies
# already installed take updates signed with it only. It needs Node (npx) and the GitHub CLI signed
# in with access to the repository. It won't replace a key already made.

set -euo pipefail

REPO="openp41ge/apps"
KEY="$HOME/.tauri/openp41ge-updates.key"

fail() { printf '\nStopped: %s\n' "$*" >&2; exit 1; }

[ -e "$KEY" ] && fail "$KEY exists already: the updates are signed with it (delete it only to start again, which leaves installed copies without updates)."
command -v npx >/dev/null || fail "npx (Node) isn't installed."
gh auth status >/dev/null 2>&1 || fail "the GitHub CLI isn't signed in (gh auth login)."

mkdir -p "$(dirname "$KEY")"
npx --yes @tauri-apps/cli@^2 signer generate -w "$KEY"
[ -s "$KEY" ] && [ -s "$KEY.pub" ] || fail "no key was made."
chmod 600 "$KEY"

printf '\nThe password you just gave the key, again, for GitHub: '
read -rs password
printf '\n'
gh secret set TAURI_SIGNING_PRIVATE_KEY -R "$REPO" < "$KEY"
printf '%s' "$password" | gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD -R "$REPO"

printf '\nDone. The key is %s, and the secrets are set on %s.\nIts public half (for tauri.conf.json), %s.pub:\n\n' "$KEY" "$REPO" "$KEY"
cat "$KEY.pub"
printf '\n'
