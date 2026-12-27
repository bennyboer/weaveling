#!/bin/sh
set -eu

cd /opt/weaveling-monitoring
exec docker compose --env-file /etc/weaveling-monitoring/monitoring.env "$@"
