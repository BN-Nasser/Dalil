#!/bin/bash
# Build a signed APT repository (flat pool, stable/main, amd64) from .deb
# files. Usage: make-apt-repo.sh <dist-dir> <output-dir>
# Signing: APT_SIGNING_KEY (armored private key) in the environment, or a
# local keyring key named by APT_SIGNING_KEY_ID. The public key is written
# to <output-dir>/dalil-archive-keyring.asc for the install instructions.
set -euo pipefail
umask 022
dist=${1:?dist dir}
out=${2:?output dir}
mkdir -p "$out/pool/main/d/dalil" "$out/dists/stable/main/binary-amd64"
cp "$dist"/dalil_*_amd64.deb "$out/pool/main/d/dalil/"

cd "$out"
dpkg-scanpackages --arch amd64 pool > dists/stable/main/binary-amd64/Packages
gzip -kf dists/stable/main/binary-amd64/Packages

cat > dists/stable/Release <<EOF
Origin: Dalil
Label: Dalil
Suite: stable
Codename: stable
Architectures: amd64
Components: main
Description: Dalil file manager — signed APT repository
Date: $(date -Ru)
EOF
# Hashes for Packages files.
{
  echo "SHA256:"
  for f in dists/stable/main/binary-amd64/Packages \
           dists/stable/main/binary-amd64/Packages.gz; do
    printf ' %s %8d %s\n' "$(sha256sum "$f" | cut -d' ' -f1)" \
      "$(stat -c%s "$f")" "${f#dists/stable/}"
  done
} >> dists/stable/Release

export GNUPGHOME=${GNUPGHOME:-$(mktemp -d)}
chmod 700 "$GNUPGHOME"
if [ -n "${APT_SIGNING_KEY:-}" ]; then
  printf '%s' "$APT_SIGNING_KEY" | gpg --batch --import
fi
key_id=${APT_SIGNING_KEY_ID:-$(gpg --list-secret-keys --with-colons |
  awk -F: '/^sec/{print $5; exit}')}
[ -n "$key_id" ] || { echo "no APT signing key available" >&2; exit 1; }
gpg --batch --yes --armor --export "$key_id" > dalil-archive-keyring.asc
gpg --batch --yes --armor --detach-sign \
  -o dists/stable/Release.gpg dists/stable/Release
gpg --batch --yes --clearsign \
  -o dists/stable/InRelease dists/stable/Release
echo "APT repository written to $out (key $key_id)"
