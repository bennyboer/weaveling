#!/bin/sh
set -eu

way=$1
image=$2

cd /opt/weaveling

refuse() {
    echo "refused: $1" >&2
    exit 2
}

case "$way" in
    rolling|afresh) ;;
    *) refuse "the way is rolling or afresh, not '$way'" ;;
esac

compose() {
    weaveling-compose "$@"
}

taken=$(docker create "$image")
trap 'docker rm "$taken" > /dev/null 2>&1 || true' EXIT

carried="compose.yaml Caddyfile weaveling.toml shipping.alloy"
for file in $carried; do
    docker cp "$taken:/usr/share/weaveling/deploy/$file" "$file.next"
done
echo "WEAVELING_IMAGE=$image" > image.env.next

postgres_major() {
    [ -f "$1" ] || return 0
    sed -n 's/^ *image: postgres:\([0-9][0-9]*\).*/\1/p' "$1" | head -n 1
}
was=$(postgres_major compose.yaml)
comes=$(postgres_major compose.yaml.next)
if [ "$way" = rolling ] && [ -n "$was" ] && [ "$was" != "$comes" ]; then
    refuse "PostgreSQL $was would become $comes, which cannot read what $was wrote; upgrade it by hand"
fi

docker compose --env-file /etc/weaveling/weaveling.env --env-file image.env.next \
    -f compose.yaml.next pull --quiet ||
    refuse "the images compose.yaml names could not be pulled; nothing was changed"

caddy=$(sed -n 's/^ *image: \(caddy:[^ ]*\).*/\1/p' compose.yaml.next | head -n 1)
checked=$(docker run --rm -v "$PWD/Caddyfile.next:/etc/caddy/Caddyfile:ro" "$caddy" \
    caddy validate --config /etc/caddy/Caddyfile 2>&1) || {
    echo "$checked" | tail -n 5 >&2
    refuse "the image's Caddyfile is not valid; nothing was changed"
}

site=/usr/share/weaveling/site
docker cp "$taken:$site/build" build.next
build=$(cat build.next)
rm build.next
echo "$build" | grep -Eqx '[0-9a-f]{16,64}' || refuse "the image names no build of its client"
mkdir -p builds
if [ ! -d "builds/$build" ]; then
    rm -rf "builds/$build.next"
    mkdir "builds/$build.next"
    for part in pkg js start.js catalogue; do
        docker cp "$taken:$site/$part" "builds/$build.next/"
    done
    test -s "builds/$build.next/pkg/weaveling.wasm" ||
        refuse "the image's client holds no pkg/weaveling.wasm"
    mv "builds/$build.next" "builds/$build"
fi
touch "builds/$build"

for file in $carried image.env; do
    if [ -f "$file" ]; then
        cp -p "$file" "$file.before"
    else
        rm -f "$file.before"
    fi
done
for file in $carried image.env; do
    cat "$file.next" > "$file"
    rm "$file.next"
done
mkdir -p switches

gone_back() {
    echo "failed: $1 did not come up on $image" >&2
    for file in $carried image.env; do
        if [ -f "$file.before" ]; then
            cat "$file.before" > "$file"
        fi
    done
    previous=$(sed -n 's/^WEAVELING_IMAGE=//p' image.env)
    if compose up -d --no-deps --wait --wait-timeout 180 instance-a &&
        compose exec -T caddy caddy reload --config /etc/caddy/Caddyfile; then
        echo "went back: instance-a runs $previous again, and instance-b kept running it" >&2
    else
        echo "failed: instance-a did not come up on $previous either" >&2
    fi
    echo "see: weaveling-compose logs instance-a" >&2
    exit 1
}

case "$way" in
    rolling)
        compose up -d --quiet-pull --wait caddy postgres nats \
            node-exporter cadvisor postgres-exporter nats-exporter health-prober log-shipper ||
            gone_back "caddy, postgres, nats or a watcher"
        compose up -d --quiet-pull --no-deps --force-recreate --wait health-prober log-shipper ||
            gone_back "the health prober or the log shipper"
        compose exec -T caddy caddy reload --config /etc/caddy/Caddyfile ||
            gone_back "caddy's new configuration"
        compose up -d --quiet-pull --no-deps --wait --wait-timeout 180 instance-a ||
            gone_back instance-a
        compose up -d --quiet-pull --no-deps --wait --wait-timeout 180 instance-b || {
            echo "failed: instance-b did not come up on $image; instance-a serves it alone" >&2
            echo "see: weaveling-compose logs instance-b" >&2
            exit 1
        }
        ;;
    afresh)
        compose rm --stop --force instance-a instance-b postgres nats
        docker volume rm --force weaveling_written weaveling_streamed
        compose up -d --quiet-pull --wait --wait-timeout 180
        compose up -d --quiet-pull --no-deps --force-recreate --wait health-prober log-shipper
        compose exec -T caddy caddy reload --config /etc/caddy/Caddyfile
        ;;
esac

ls -1t builds | tail -n +21 | while read -r old; do
    rm -rf "builds/$old"
done

docker image prune --force --filter "until=336h" > /dev/null
echo "deployed $image $way ($build)"
