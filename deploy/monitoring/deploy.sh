#!/bin/sh
set -eu

commit=${SSH_ORIGINAL_COMMAND:-$*}
echo "$commit" | grep -Eqx '[0-9a-f]{40}' || {
    echo "refused: expected the commit to deploy, 40 hex digits" >&2
    exit 2
}

fetched=$(mktemp -d)
trap 'rm -rf "$fetched"' EXIT

curl -fsSL --retry 3 --max-time 120 \
    "https://codeload.github.com/bennyboer/weaveling/tar.gz/$commit" \
    | tar -xz -C "$fetched" --strip-components=3 "weaveling-$commit/deploy/monitoring"

sh "$fetched/rollout.sh" "$fetched" "$commit"
