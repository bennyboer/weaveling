#!/bin/sh
set -eu

asked=${SSH_ORIGINAL_COMMAND:-$*}
way=${asked%% *}
image=${asked#* }

case $image in *[!a-z0-9@:./_-]*) image= ;; esac
echo "$image" | grep -Eqx 'ghcr\.io/[a-z0-9._/-]+@sha256:[0-9a-f]{64}' || {
    echo "refused: expected 'rolling|afresh|homepage ghcr.io/<owner>/<name>@sha256:<digest>'" >&2
    exit 2
}

home=/opt/weaveling
cd "$home"

docker pull --quiet "$image"

taken=$(docker create "$image")

if [ "$way" = homepage ]; then
    mkdir -p homepage.next
    find homepage.next -mindepth 1 -delete
    docker cp "$taken:/homepage/." homepage.next/
    docker rm "$taken" > /dev/null
    test -s homepage.next/index.html
    mkdir -p homepage
    find homepage -mindepth 1 -delete
    cp -a homepage.next/. homepage/
    rm -r homepage.next
    docker image rm "$image" > /dev/null
    echo "deployed $image homepage"
    exit 0
fi

for carried in compose.yaml Caddyfile weaveling.toml; do
    docker cp "$taken:/usr/share/weaveling/deploy/$carried" "$carried.next"
    cat "$carried.next" > "$carried"
    rm "$carried.next"
done

site=/usr/share/weaveling/site
docker cp "$taken:$site/build" build.next
build=$(cat build.next)
rm build.next
echo "$build" | grep -Eqx '[0-9a-f]{16,64}' || {
    echo "refused: the image names no build of its client" >&2
    exit 2
}
mkdir -p builds
if [ ! -d "builds/$build" ]; then
    rm -rf "builds/$build.next"
    mkdir "builds/$build.next"
    for part in pkg js start.js catalogue; do
        docker cp "$taken:$site/$part" "builds/$build.next/"
    done
    test -s "builds/$build.next/pkg/weaveling.wasm"
    mv "builds/$build.next" "builds/$build"
fi
touch "builds/$build"
docker rm "$taken" > /dev/null

echo "WEAVELING_IMAGE=$image" > image.env

compose() {
    weaveling-compose "$@"
}

case "$way" in
    rolling)
        compose up -d --quiet-pull --wait caddy postgres nats
        compose exec -T caddy caddy reload --config /etc/caddy/Caddyfile
        for instance in instance-a instance-b; do
            compose up -d --quiet-pull --no-deps --wait --wait-timeout 180 "$instance"
        done
        ;;
    afresh)
        compose rm --stop --force instance-a instance-b postgres nats
        docker volume rm --force weaveling_written weaveling_streamed
        compose up -d --quiet-pull --wait --wait-timeout 180
        compose exec -T caddy caddy reload --config /etc/caddy/Caddyfile
        ;;
    *)
        echo "refused: the way is rolling, afresh or homepage, not '$way'" >&2
        exit 2
        ;;
esac

ls -1t builds | tail -n +21 | while read -r old; do
    rm -rf "builds/$old"
done

docker image prune --force --filter "until=336h" > /dev/null
echo "deployed $image $way ($build)"
