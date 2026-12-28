#!/bin/sh
set -eu

commit=${SSH_ORIGINAL_COMMAND:-$*}
echo "$commit" | grep -Eqx '[0-9a-f]{40}' || {
    echo "refused: expected the commit to deploy, 40 hex digits" >&2
    exit 2
}

compared=$(curl -fsS --retry 3 --max-time 30 \
    "https://api.github.com/repos/bennyboer/weaveling/compare/$commit...main") || {
    echo "refused: GitHub could not say whether $commit is on main" >&2
    exit 2
}
echo "$compared" | grep -Eq '"status": *"(ahead|identical)"' || {
    echo "refused: $commit is not on main" >&2
    exit 2
}

fetched=$(mktemp -d)
trap 'rm -rf "$fetched"' EXIT

curl -fsSL --retry 3 --max-time 120 \
    "https://codeload.github.com/bennyboer/weaveling/tar.gz/$commit" \
    | tar -xz -C "$fetched" --strip-components=3 "weaveling-$commit/deploy/monitoring"

sh "$fetched/rollout.sh" "$fetched" "$commit"
