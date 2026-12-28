#!/bin/sh
set -eu

asked=${SSH_ORIGINAL_COMMAND:-$*}
way=${asked%% *}
image=${asked#* }

exec 9> /opt/weaveling/.deploying
flock -w 1800 9 || {
    echo "refused: another deployment has held the box for half an hour" >&2
    exit 75
}

if [ "$way" = maintenance ]; then
    switches=/opt/weaveling/switches
    case "$image" in
        on)
            mkdir -p "$switches"
            touch "$switches/maintained"
            ;;
        off)
            rm -f "$switches/maintained"
            ;;
        *)
            echo "refused: expected 'maintenance on|off'" >&2
            exit 2
            ;;
    esac
    echo "maintenance $image"
    exit 0
fi

case $image in *[!a-z0-9@:./_-]*) image= ;; esac
echo "$image" | grep -Eqx 'ghcr\.io/[a-z0-9._/-]+@sha256:[0-9a-f]{64}' || {
    echo "refused: expected 'rolling|afresh|homepage ghcr.io/<owner>/<name>@sha256:<digest>' or 'maintenance on|off'" >&2
    exit 2
}

case "$way" in
    rolling|afresh|homepage) ;;
    *)
        echo "refused: the way is rolling, afresh or homepage, not '$way'" >&2
        exit 2
        ;;
esac

cd /opt/weaveling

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

docker cp "$taken:/usr/share/weaveling/deploy/rollout.sh" rollout.sh.next
docker rm "$taken" > /dev/null
chmod 755 rollout.sh.next
mv rollout.sh.next rollout.sh
exec ./rollout.sh "$way" "$image"

