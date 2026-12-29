#!/usr/bin/env bash
# Écrit `latest.json`, que lisent les applications installées pour savoir qu'une nouvelle version
# existe, où la télécharger et avec quelle signature la vérifier.
# Usage : annoncer-version.sh <tag> <propriétaire/dépôt> <dossier des fichiers .sig>
set -euo pipefail

tag=${1:?tag} repo=${2:?dépôt} dir=${3:?dossier}

# Une entrée « système: { url, signature } », d'après le seul fichier qui correspond au motif.
entry() {
  local files=("$dir"/$2.sig)
  if [ ${#files[@]} -ne 1 ] || [ ! -s "${files[0]}" ]; then
    echo "Il faut exactement une signature, non vide, pour $1 ($2.sig)." >&2
    return 1
  fi
  local name
  name=$(basename "${files[0]}" .sig)
  jq -n --arg system "$1" --rawfile signature "${files[0]}" \
    --arg url "https://github.com/$repo/releases/download/$tag/$name" \
    '{($system): {url: $url, signature: ($signature | rtrimstr("\n"))}}'
}

mac=$(entry darwin-aarch64 '*.app.tar.gz')
appimage=$(entry linux-x86_64-appimage '*.AppImage')
deb=$(entry linux-x86_64-deb '*.deb')

platforms=$(jq -s add <<<"$mac $appimage $deb")
jq -n --arg version "${tag#v}" --argjson platforms "$platforms" \
  '{version: $version, platforms: $platforms}' >"$dir/latest.json"
