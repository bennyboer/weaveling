#!/bin/sh
set -eu

asked=${SSH_ORIGINAL_COMMAND:-$*}
way=${asked%% *}
image=${asked#* }

refuse() {
    echo "refused: $1" >&2
    exit 2
}

exec 9> /opt/weaveling/.deploying
flock -w 240 9 || {
    echo "refused: another deployment has held the box for four minutes" >&2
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
            refuse "expected 'maintenance on|off'"
            ;;
    esac
    echo "maintenance $image"
    exit 0
fi

case "$way" in
    rolling|afresh) named=weaveling ;;
    homepage) named=weaveling-homepage ;;
    *) refuse "the way is rolling, afresh, homepage or maintenance, not '$way'" ;;
esac

case $image in *[!a-z0-9@:./_-]*) image= ;; esac
echo "$image" | grep -Eqx "ghcr\.io/bennyboer/$named@sha256:[0-9a-f]{64}" ||
    refuse "expected '$way ghcr.io/bennyboer/$named@sha256:<digest>'"

cd /opt/weaveling

tries=0
until timeout 300 docker pull --quiet "$image"; do
    tries=$((tries + 1))
    [ "$tries" -lt 3 ] || refuse "the image could not be pulled in three tries"
    sleep 10
done

taken=$(docker create "$image")
trap 'docker rm "$taken" > /dev/null 2>&1 || true' EXIT

if [ "$way" = homepage ]; then
    mkdir -p homepage.next
    find homepage.next -mindepth 1 -delete
    docker cp "$taken:/homepage/." homepage.next/
    test -s homepage.next/index.html || refuse "the image holds no homepage/index.html"
    mkdir -p homepage
    find homepage -mindepth 1 -delete
    cp -a homepage.next/. homepage/
    rm -r homepage.next
    docker image rm "$image" > /dev/null
    echo "deployed $image homepage"
    exit 0
fi

docker cp "$taken:/usr/share/weaveling/deploy/rollout.sh" rollout.sh.next
chmod 755 rollout.sh.next
mv rollout.sh.next rollout.sh

: > rollout.log
rm -f rollout.status
setsid sh -c './rollout.sh "$1" "$2" > rollout.log 2>&1; echo $? > rollout.status' \
    rollout "$way" "$image" < /dev/null &
rolling=$!
tail -n +1 --pid="$rolling" -f rollout.log
exit "$(cat rollout.status 2> /dev/null || echo 1)"
