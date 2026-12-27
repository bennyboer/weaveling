#!/bin/sh
set -eu

fetched=$1
commit=$2
home=/opt/weaveling-monitoring

test -s "$fetched/compose.yaml"

find "$home" -mindepth 1 -delete
cp -R "$fetched/." "$home/"

weaveling-monitoring-compose up -d --quiet-pull --force-recreate --remove-orphans --wait
docker image prune --force --filter "until=336h" > /dev/null
echo "deployed $commit"
