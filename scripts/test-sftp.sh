#!/bin/sh
# Disposable integration environment. No user SSH config or keys are mounted.
set -eu
fixture=$(mktemp -d)
one="" two=""
cleanup() {
    if [ -n "$one" ]; then docker rm -f "$one" >/dev/null; fi
    if [ -n "$two" ]; then docker rm -f "$two" >/dev/null; fi
    rm -rf "$fixture"
}
trap cleanup EXIT
umask 077
openssl rand -hex 24 > "$fixture/password"
ssh-keygen -q -t ed25519 -N '' -f "$fixture/id"
docker build -q -t funiz-sftp-fixture:local tests/sftp >/dev/null
for n in 1 2; do
    container=$(docker run -d --rm -p 127.0.0.1::22 --tmpfs /fixture:size=2m,mode=0755 --mount "type=bind,source=$fixture/id.pub,target=/run/fixture/id.pub,readonly" --mount "type=bind,source=$fixture/password,target=/run/fixture/password,readonly" funiz-sftp-fixture:local)
    if [ "$n" = 1 ]; then one=$container; else two=$container; fi
    docker port "$container" 22 | awk -F: '{print $NF}' > "$fixture/port$n"
    attempts=0
    until docker exec "$container" test -f /fixture/document.txt; do
        attempts=$((attempts+1)); [ "$attempts" -lt 100 ] || exit 1; sleep 0.15
    done
    docker exec "$container" cat /etc/ssh/ssh_host_ed25519_key.pub > "$fixture/host$n.pub"
done
FUNIZ_SFTP_FIXTURE="$fixture" ssh-agent sh -c 'ssh-add "$FUNIZ_SFTP_FIXTURE/id" 2>/dev/null && cargo test --locked --test sftp_save -- --ignored && cargo test --locked --all-features --lib over_disposable_ssh -- --ignored'
