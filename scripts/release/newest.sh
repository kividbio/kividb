#!/usr/bin/env bash
# newest.sh TAG: whether TAG is the highest stable release, and the highest of
# its minor, as `newest=true|false` and `newest_of_minor=true|false`. For
# release.yml: a patch of an older minor does not become GitHub's latest
# release, `latest` on Docker, or what Homebrew installs. TAG counts whether or
# not it is in the clone this is run in; release candidates do not, and neither do
# withdrawn releases (.github/withdrawn-releases, beside this script).
set -euo pipefail
tag="${1:?usage: newest.sh TAG}"
here="$(dirname "${BASH_SOURCE[0]}")"
withdrawn="$(grep -v -e '^#' -e '^[[:space:]]*$' "$here/../../.github/withdrawn-releases" 2>/dev/null || true)"
releases="$({ git tag --list 'v*'; echo "$tag"; } |
    grep -E '^v[0-9]+\.[0-9]+\.[0-9]+$' |
    grep -vxF -f <(printf '%s\n' "${withdrawn:-//none//}") | sort -uV)"
minor="${tag%.*}."
highest="$(tail -n 1 <<<"$releases")"
of_minor="$(awk -v m="$minor" 'index($0, m) == 1' <<<"$releases" | tail -n 1)"
is() { if [ "$1" = "$tag" ]; then echo true; else echo false; fi; }
echo "newest=$(is "$highest")"
echo "newest_of_minor=$(is "$of_minor")"
