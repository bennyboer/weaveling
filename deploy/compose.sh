#!/bin/sh
set -eu

cd /opt/weaveling
exec docker compose --env-file /etc/weaveling/weaveling.env --env-file image.env "$@"
