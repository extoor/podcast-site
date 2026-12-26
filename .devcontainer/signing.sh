#!/bin/sh
# Commits and tags of the site's repositories are signed with an SSH key of the container's own
# (docs/dev.md, "Commit signing"): made here once, kept in the gh volume, never in a repository.
# Run by post-create.sh; again by hand after a repository is cloned: sh .devcontainer/signing.sh
set -eu

key=$HOME/.config/gh/git-signing
signers=$HOME/.config/gh/allowed_signers
email='283982+extoor@users.noreply.github.com'
here=$(cd "$(dirname "$0")/.." && pwd)

if [ ! -f "$key" ]; then
  (umask 077; ssh-keygen -q -t ed25519 -N '' -C 'dev-container signing' -f "$key")
  echo "A new signing key. Add it on GitHub (Settings, SSH and GPG keys, New SSH key, type: Signing Key):"
  cat "$key.pub"
fi
printf '%s namespaces="git" %s\n' "$email" "$(cut -d' ' -f1,2 "$key.pub")" > "$signers"

for repo in "$here" "$here/../audiocore" "$here/../quasar-player"; do
  [ -e "$repo/.git" ] || continue
  while read -r name value; do
    git -C "$repo" config --local "$name" "$value"
  done <<EOF
user.email $email
user.signingkey $key.pub
gpg.format ssh
gpg.ssh.allowedSignersFile $signers
commit.gpgsign true
tag.gpgsign true
EOF
done
