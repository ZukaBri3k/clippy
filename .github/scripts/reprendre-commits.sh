#!/usr/bin/env bash
# release-please lit les commits du plus récent au plus ancien, d'après leur date, et s'arrête à
# la release précédente. Un commit plus ancien qu'elle, mais fusionné après, serait oublié. Ce
# script rappelle ces commits dans un commit vide, que release-please lira.
set -euo pipefail

title="chore: reprendre les commits antérieurs à la release précédente"
convention='^[a-z]+(\([^)]*\))?!?: '

tag=$(git describe --tags --abbrev=0 --match 'v*' 2>/dev/null) || exit 0
# La tâche a été relancée.
if [ "$(git log -1 --format=%s)" = "$title" ]; then exit 0; fi

released=$(git log -1 --format=%ct "$tag")
body=""
while read -r date commit; do
  [ "$date" -le "$released" ] || continue
  git log -1 --format=%s "$commit" | grep -qE "$convention" || continue
  body+="BEGIN_NESTED_COMMIT"$'\n'"$(git log -1 --format=%B "$commit")"$'\n'"END_NESTED_COMMIT"$'\n'
done < <(git log --no-merges --format='%ct %H' "$tag..HEAD")
[ -n "$body" ] || exit 0

git commit --quiet --allow-empty -m "$title" -m "$body"
git push --quiet origin "HEAD:${1:?branche}"
