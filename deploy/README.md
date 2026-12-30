# Serving weaveling.de

The app is served at `app.weaveling.de`, and `weaveling.de` is the site in `homepage/` that introduces it, served by Caddy itself. The site is built with Zola into an image of its own, `ghcr.io/<owner>/weaveling-homepage`; to see it locally, run `docker run --rm -p 1111:1111 -v ${PWD}/homepage:/site -w /site ghcr.io/getzola/zola:v0.23.6 serve -i 0.0.0.0 -u http://localhost` and open http://localhost:1111. Both names need a DNS record pointing to the server, an A record and, if the server has IPv6, an AAAA record.

The image carries its own `compose.yaml`, `Caddyfile`, `weaveling.toml` and `rollout.sh`, so a deployment takes them from the image it runs. Only `deploy.sh` and `compose.sh` are put on the server by hand: `deploy.sh` is the one command the deploy key may run, and `compose.sh` runs Compose with the server's settings. `deploy.sh` takes one way at a time: it waits up to four minutes for a lock on `/opt/weaveling/.deploying`, so the deployment, the homepage and the maintenance switch, each with its own concurrency group on GitHub, never change the server at once and never cancel each other. It only checks what it is asked, takes only images of this repository's own two packages, pulls the image, trying three times, and hands over to the `rollout.sh` inside it, which does the rest; so a change to how the app is rolled out needs no new script on the server. The rollout runs on its own, so a dropped SSH session does not stop it half way; it writes to `/opt/weaveling/rollout.log`, which `deploy.sh` shows as it goes. Before it changes anything, `rollout.sh` pulls every image the new `compose.yaml` names, checks the new Caddyfile and refuses a new major version of PostgreSQL. If instance-a does not become healthy, it puts the files and image before back and instance-a on the old image, and says so; instance-b never left the old one. The workflow `.github/workflows/deploy.yml` builds the image once `check` passed on `main`, pushes it to the GitHub Container Registry and runs `deploy.sh` over SSH, *rolling* unless *afresh* is picked by hand. A commit that is no longer the tip of `main` by the time its `check` passed is not deployed, so a later commit is never replaced by an earlier one. The homepage goes its own way: `.github/workflows/homepage.yml` runs on every push to `main` that changes `homepage/`, builds its image in a minute and runs `deploy.sh` as *homepage*, which only swaps the files Caddy serves. `check` skips pushes that change nothing but the homepage. Both packages must be public, so that the server can pull them without logging in.

Each build of the client is named by a hash of its files, which the image holds in `/usr/share/weaveling/site/build`, with the time it was built in `built-at` beside it. Before the instances are replaced, `rollout.sh` copies the build's `pkg`, `js`, `start.js` and `catalogue` into `/opt/weaveling/builds/<build>`, and Caddy serves them at `/b/<build>/`, cached for good. The page loads the client from there, so a tab opened before a deployment keeps loading the files of its own build. The page and the live socket both name the build, so a tab running an earlier one offers to reload. The 20 builds deployed last are kept; `rollout.sh` removes older ones after a deployment went through. `du -sh /opt/weaveling/builds` tells how much room they take.

## The server, once

On Ubuntu 26.04, as root first, then as an admin user of your own:

1. **An admin user:** `adduser <you>`, `usermod -aG sudo <you>`, and your own key with a passphrase in `/home/<you>/.ssh/authorized_keys`. Try logging in with it and `sudo -v` before going on.
2. **SSH:** a file `/etc/ssh/sshd_config.d/00-hardening.conf` with `Port <ssh port>`, `PasswordAuthentication no`, `KbdInteractiveAuthentication no` and `PermitRootLogin no`. The `00-` makes it win over the files the image brings. Check with `sshd -t` and `sshd -T`. Ubuntu starts SSH through `ssh.socket`, so a new port needs `systemctl daemon-reload` and `systemctl restart ssh.socket ssh.service`. Keep a session open until a new one gets in.
3. **Firewall:** `ufw default deny incoming`, `ufw allow <ssh port>/tcp`, `ufw allow 80/tcp`, `ufw allow 443`, `ufw enable`. Docker publishes past ufw, so publish nothing else in the Compose file but the exporters, which listen only on the WireGuard address (see [Monitoring](#monitoring-once)).
4. **Docker** Engine and its Compose plugin, from Docker's apt repository. It starts at boot, and every container has `restart: unless-stopped`.
   The containers log to journald, which keeps logs for 30 days at most, as the privacy page promises: a file `/etc/systemd/journald.conf.d/retention.conf` with `[Journal]`, `MaxRetentionSec=29day`, `MaxFileSec=1day` and `SystemMaxUse=2G`, then `systemctl restart systemd-journald`. journald deletes whole files of a day, so 29 days keep nothing past 30. Security updates come by themselves through `unattended-upgrades`, which Ubuntu turns on; on a Debian box, `apt install unattended-upgrades` and `dpkg-reconfigure -plow unattended-upgrades`.
5. **The deploy user:** `adduser --disabled-password --gecos "" deploy`, `usermod -aG docker deploy`. Your admin user stays out of the `docker` group and uses `sudo`.
6. **The scripts:** `install -o root -g root -m 755 deploy.sh /usr/local/bin/weaveling-deploy` and `install -o root -g root -m 755 compose.sh /usr/local/bin/weaveling-compose`, and their folder `install -o deploy -g deploy -m 755 -d /opt/weaveling`. Copy one again only when it changes here, which is seldom.
7. **The deploy key:** a new key pair for the workflow alone, with **no passphrase**, since the workflow cannot type one. Its public key goes in `~deploy/.ssh/authorized_keys` as `command="/usr/local/bin/weaveling-deploy",restrict ssh-ed25519 AAAA…`. Try it with `ssh -p <ssh port> -i <key> -o IdentitiesOnly=yes -o BatchMode=yes deploy@<host> whoami`: it must answer `refused: expected …` without asking for anything.
8. **The secrets,** in `/etc/weaveling` (`install -o deploy -g deploy -m 700 -d /etc/weaveling`):
   - `weaveling.env`, mode 600, owned by deploy, holding only `POSTGRES_PASSWORD=…` and `WATCHED_AT=10.77.0.1`, the app box's WireGuard address; every other setting is in `weaveling.toml` here in the repository;
   - `resend.key`, `totp.key`, `address.key`, `passkey_sealing.key`, the last three each from `openssl rand -hex 32`, mode 400 and owned by uid 10001, who runs the instances: `chown 10001:10001 /etc/weaveling/*.key`. The Resend key is best one with sending access to `weaveling.de` only.

   Keep a copy of all five somewhere safe. Without `totp.key`, every account loses its two-step sign-in; without `address.key`, every address that unsubscribed or blocked a project may be reached again. `passkey_sealing.key` only seals sign-ins in progress and `resend.key` can be made anew, see [Secrets and settings](#secrets-and-settings).

## Monitoring, once

A second, small box (Debian 13 at netcup, hardened like steps 1 to 4 above) watches the app box from outside. The two talk through WireGuard: the app box is `10.77.0.1`, the monitoring box `10.77.0.2`. On the app box, `node-exporter`, `cadvisor`, `postgres-exporter` and `nats-exporter` from the Compose file listen on `10.77.0.1` only, on ports 9100, 9101, 9187 and 7777, and so does `health-prober` on 9115, which asks each instance's health check from inside, as Caddy hides which instance answers. Only the app box takes connections on the tunnel's port; the monitoring box opens the tunnel and keeps it open.

1. **WireGuard on both boxes:** `apt install wireguard`, then in `/etc/wireguard` with `umask 077`: `wg genkey | tee private.key | wg pubkey > public.key`. The private keys never leave their box.
2. **The app box's `/etc/wireguard/wg0.conf`:**

   ```ini
   [Interface]
   Address = 10.77.0.1/24
   ListenPort = 51820
   PrivateKey = <the app box's private.key>
   PostUp = iptables -t raw -A PREROUTING ! -i %i -d 10.77.0.1 -j DROP
   PreDown = iptables -t raw -D PREROUTING ! -i %i -d 10.77.0.1 -j DROP

   [Peer]
   PublicKey = <the monitoring box's public.key>
   AllowedIPs = 10.77.0.2/32
   ```

   The `raw` rule drops anything for `10.77.0.1` that did not come through the tunnel, before Docker's own rules see it, since Docker publishes past ufw.
3. **The monitoring box's `/etc/wireguard/wg0.conf`:**

   ```ini
   [Interface]
   Address = 10.77.0.2/24
   PrivateKey = <the monitoring box's private.key>

   [Peer]
   PublicKey = <the app box's public.key>
   Endpoint = <the app box's public address>:51820
   AllowedIPs = 10.77.0.1/32
   PersistentKeepalive = 25
   ```

4. **The app box's firewall:** `ufw allow from <the monitoring box's public address> to any port 51820 proto udp`, and for `node-exporter`, which runs in the host's network and so behind ufw, `ufw allow in on wg0 from 10.77.0.2 to any port 9100 proto tcp`.
5. **Start it on both:** `systemctl enable --now wg-quick@wg0`. `wg show` names the peer with a recent handshake, and `ping 10.77.0.1` from the monitoring box answers.
6. **Docker after WireGuard:** the exporters can only publish on `10.77.0.1` once it exists, so on the app box `/etc/systemd/system/docker.service.d/after-wireguard.conf` holds `[Unit]`, `Wants=wg-quick@wg0.service` and `After=wg-quick@wg0.service`, then `systemctl daemon-reload`.
7. **The exporters:** `WATCHED_AT=10.77.0.1` in `/etc/weaveling/weaveling.env`; the next deployment starts them. From the monitoring box, `curl -s 10.77.0.1:9100/metrics | head` and the same for 9101, 9187 and 7777 answer; from anywhere else, nothing does.

The monitoring box runs `monitoring/`: Prometheus, which keeps 30 days, Alertmanager, which mails through Resend, a `blackbox-exporter` asking `https://app.weaveling.de/api/service/health` from outside and checking the certificates of all three names, and Grafana at `monitoring.weaveling.de` behind Caddy. Caddy asks for a name and password first, then Grafana for its own sign-in. Grafana opens on the dashboard *Weaveling*, whose top row tells whether every target is up, whether Alertmanager is reachable and whether alert mails failed, so a look at it also tells that alerting works. The dashboard is `monitoring/grafana/dashboards/weaveling.json` and cannot be changed in Grafana; to change it, change the file. The limits are in `monitoring/rules.yml`, each alert marked `page` or `mail`; a `page` alert is mailed again every hour while it lasts, a `mail` one every four hours; `docker run --rm -v ${PWD}/deploy/monitoring:/m -w /m --entrypoint promtool prom/prometheus:v3.17.0 test rules rules_test.yml` tests them. Nothing reports when the monitoring box itself is down: whether `monitoring.weaveling.de` answers is looked at by hand.

8. **Docker** on the monitoring box as on the app box, with the same journald retention. A DNS A record for `monitoring.weaveling.de` pointing to it, and an AAAA record only if the box answers on that IPv6 address, as Let's Encrypt tries it first. `ufw allow 80/tcp` and `ufw allow 443`.
9. **A Resend key** with sending access to `weaveling.de` only.
10. **The deploy user and folders:** `adduser --disabled-password --gecos "" deploy`, `usermod -aG docker deploy`, `install -o deploy -g deploy -m 755 -d /opt/weaveling-monitoring`. Then **the secrets,** in `/etc/weaveling-monitoring` (`install -o deploy -g deploy -m 700 -d /etc/weaveling-monitoring`, so the deployment can read `monitoring.env`): `resend.key`, mode 400 and owned by `nobody`, who runs Alertmanager: `chown nobody:nogroup /etc/weaveling-monitoring/resend.key`. `grafana_admin.password`, a long random password for Grafana's `admin`, mode 400 and owned by uid 472, who runs Grafana: `chown 472:0`. `watchers.caddy`, mode 644, with the name and password Caddy asks for, the password hashed by `docker run --rm -it caddy:2.11.9-alpine caddy hash-password` (it asks for it):

    ```
    basic_auth {
    	<name> <hash>
    }
    ```

    And `monitoring.env`, mode 600 and owned by deploy, holding `ALERTS_TO=<the address alerts go to>`.
11. **Deployed by GitHub:** the workflow `.github/workflows/monitoring.yml` runs on every push to `main` that changes `deploy/monitoring/`. It checks Prometheus's configuration and rules, Alertmanager's configuration, the Caddyfile and the Compose file, and only then sends the commit over SSH to the box. There `deploy.sh` makes sure the commit is on `main`, so a commit pushed to a fork is refused, then fetches `deploy/monitoring/` of that commit from GitHub and hands over to the `rollout.sh` in it, which swaps the files in `/opt/weaveling-monitoring` and recreates the containers. The secrets in `/etc/weaveling-monitoring` never pass through GitHub. Once, on the box:
    - `install -o root -g root -m 755 deploy.sh /usr/local/bin/weaveling-monitoring-deploy` and `install -o root -g root -m 755 compose.sh /usr/local/bin/weaveling-monitoring-compose`, which is `docker compose` in `/opt/weaveling-monitoring` with the box's settings, so `sudo weaveling-monitoring-compose ps` or `logs`;
    - a new key pair with no passphrase, its public key in `~deploy/.ssh/authorized_keys` as `command="/usr/local/bin/weaveling-monitoring-deploy",restrict ssh-ed25519 AAAA…`;
    - on GitHub an environment `monitoring.weaveling.de`, deployable from `main` only, with `DEPLOY_HOST`, `DEPLOY_PORT`, `DEPLOY_SSH_KEY` and `DEPLOY_KNOWN_HOSTS` as for the app box, but for this box.

    Copy `deploy.sh` or `compose.sh` again only when they change here. A deployment can be started by hand under *Actions*, *monitoring*, *Run workflow*.
12. **Check it:** open https://monitoring.weaveling.de, sign in at Caddy, then as `admin` at Grafana. Once, under *Administration*, *General*, *Default preferences*, pick *Weaveling* as the home dashboard; Grafana keeps that in its volume. Grafana 13 cannot take it from a file: `default_home_dashboard_path` leads to a dashboard it then does not find. The top row is green. Prometheus and Alertmanager themselves are reached only through `ssh -L 9090:localhost:9090 -L 9093:localhost:9093 weaveling-monitoring`, at http://localhost:9090/targets and http://localhost:9093. A test mail: `sudo weaveling-monitoring-compose exec alertmanager amtool alert add Test --annotation=summary="A test, to be ignored" --alertmanager.url=http://localhost:9093` arrives within a minute.
13. **Loki, for the logs:** Loki runs beside Prometheus and keeps the logs 29 days, so nothing is kept past 30. The app box sends them to it through the tunnel, so it publishes its port on the monitoring box's WireGuard address `10.77.0.2` alone. Before the first deployment, on the monitoring box:
    - in its `/etc/wireguard/wg0.conf`, under `[Interface]`, the same `raw` rule as on the app box, for its own address:

      ```ini
      PostUp = iptables -t raw -A PREROUTING ! -i %i -d 10.77.0.2 -j DROP
      PreDown = iptables -t raw -D PREROUTING ! -i %i -d 10.77.0.2 -j DROP
      ```

      then `systemctl restart wg-quick@wg0`;
    - Docker after WireGuard, as on the app box: `/etc/systemd/system/docker.service.d/after-wireguard.conf` with `[Unit]`, `Wants=wg-quick@wg0.service` and `After=wg-quick@wg0.service`, then `systemctl daemon-reload`.

    Check it after the deployment: on the app box, `curl -s 10.77.0.2:3100/ready` answers `ready`. From anywhere outside the tunnel, the monitoring box's port 3100 does not answer.
14. **The logs sent to Loki:** `log-shipper` on the app box, Grafana Alloy with `shipping.alloy` from the image, reads the containers' entries from the journal and sends them through the tunnel, each labelled with `box` and its Compose `service`. Caddy writes an access log for both sites as JSON, without the values of `token` and `search` in the query; `Cookie`, `Authorization`, `Referer` and `Origin` it never writes. If the tunnel or Loki is away, it keeps trying for about six hours before it drops anything, and `LogsDropped` tells when it did. It reads `/var/log/journal`, so the journal must be kept on disk: `ls /var/log/journal` names a folder. If not, `mkdir -p /var/log/journal` and `systemctl restart systemd-journald`. Its own metrics are published on `WATCHED_AT` at 12345, so Prometheus notices when it stops. In Grafana, *Explore* with *Loki* and `{box="app"}` shows what arrived.

## GitHub, once

- An environment `weaveling.de`, deployable from `main` only, with the secrets `DEPLOY_HOST`, `DEPLOY_PORT`, `DEPLOY_SSH_KEY` and `DEPLOY_KNOWN_HOSTS`. They belong to the environment, not the repository, so only the deploy job sees them.
- `DEPLOY_SSH_KEY` is the whole private key, from `-----BEGIN` to `-----END` and its line break.
- `DEPLOY_KNOWN_HOSTS` is the server's host key with the port in brackets, as ssh looks it up for a port other than 22. On the server: `echo "[<host>]:<ssh port> $(cut -d' ' -f1,2 /etc/ssh/ssh_host_ed25519_key.pub)"`.
- After their first push, the packages `weaveling` and `weaveling-homepage` made public in their settings, so the server pulls them without signing in.

## The first deployment

In this order, as each step needs the one before:

1. WireGuard up on both boxes ([Monitoring](#monitoring-once), steps 1 to 6), since the instances and exporters publish on `10.77.0.1`.
2. `install -o deploy -g deploy -m 755 -d /opt/weaveling/homepage /opt/weaveling/builds /opt/weaveling/switches`, so Docker does not make them as root.
3. *Actions*, *homepage*, *Run workflow*. It fails to pull the first time, as the package is still private: make it public, then run it again. The maintenance page and the page shown when no instance answers come with it.
4. *Actions*, *deploy*, *Run workflow* with *afresh*, and the same about the package `weaveling`.
5. The [first operator](#the-first-operator).

## On the server

`weaveling-compose` is `docker compose` in `/opt/weaveling` with the server's settings and the image deployed last, so for example:

```sh
sudo weaveling-compose ps
sudo weaveling-compose logs -f instance-a
```

`/opt/weaveling/rollout.log` tells how the last deployment went, and `/opt/weaveling/*.before` are the files it replaced.

## Rolling back

The workflow always builds the tip of `main`, so going back is a new commit that undoes the change. To run an earlier image at once, as your admin user: `sudo -u deploy weaveling-deploy rolling ghcr.io/<owner>/weaveling@sha256:<digest>`, the digest from the package's page on GitHub, where each image is tagged with its commit. This only works for an image with the same migrations: an older build refuses to start on a database a newer one has migrated. A migration edited in place needs *afresh*, which empties PostgreSQL and NATS; there are no backups yet.

An older build leaves a list of a newer shape alone, so it neither walks it nor lowers its shape. Rolling forward again does not rebuild what the older build wrote meanwhile. So after a roll-back, ask for a rebuild of the lists in the rebuilds dialog.

## Secrets and settings

Settings are in `weaveling.toml` here in the repository, so a change to one goes out with a deployment. The secrets in `/etc/weaveling` are read when an instance starts, so after changing one, `sudo weaveling-compose up -d --force-recreate --no-deps instance-a`, then the same for `instance-b`.

| Secret | Made anew |
|---|---|
| `resend.key` | Any time: a new key at Resend, the file replaced, the instances restarted, then the old key revoked. |
| `passkey_sealing.key` | Any time; only sign-ins by passkey in progress fail. |
| `totp.key` | Never: every account would lose its two-step sign-in. |
| `address.key` | Never: addresses that unsubscribed or blocked a project could be reached again. |
| `POSTGRES_PASSWORD` | PostgreSQL only reads it when its volume is made. First `sudo weaveling-compose exec postgres psql -U weaveling -c "ALTER ROLE weaveling PASSWORD '<new>'"`, then `weaveling.env`, then the instances restarted. |
| Grafana's `admin` password | It too is only read the first time: `sudo weaveling-monitoring-compose exec grafana grafana cli admin reset-admin-password <new>`, then the file. |

## Newer images

Every image in the Compose files is pinned to an exact version, so a newer one is a change here and goes out with a deployment. A new major version of PostgreSQL cannot start on the data of the one before, so `rollout.sh` refuses it; it needs a dump, *afresh* with the new version and the dump restored.

## When an alert comes

| Alert | First look |
|---|---|
| `AppUnreachable`, `InstanceUnhealthy`, `ContainerNotRunning`, `ContainerRestarting` | `sudo weaveling-compose ps`, then `sudo weaveling-compose logs --tail 200 <service>`. `/api/service/ready` on an instance names what it cannot reach. |
| `PostgresDown`, `PostgresConnectionsHigh` | `sudo weaveling-compose logs --tail 200 postgres`, and `df -h` in case the disk is full. |
| `NatsUnhealthy`, `DeliveriesWaiting`, `DeliveriesStuck` | `sudo weaveling-compose logs --tail 200 nats`, then the instances' logs for the listener named. A listener that lost its consumer declares it again by itself. |
| `OutboxStuck`, `OutboxLost` | The instances' logs for `outbox`. A message waiting 90 days is deleted, and `OutboxLost` says so. |
| `MessageGivenUp` | The refusals dialog in the app, as an operator: why it was refused, and try it again once fixed. |
| `ChoreFailing` | The instances' logs for the chore named. |
| `RebuildStuck` | The rebuilds dialog in the app, as an operator, then the instances' logs for `a list's rebuild changed` and the list named. It names a list whose walk stopped moving on. A copy waiting for its owner does not raise it. If a copy waits for long in the dialog, look at the owner's list, then ask for the copy again. |
| `ServerErrors`, `SlowAnswers` | Grafana, *Explore* with *Loki*, `{box="app", service=~"instance-.+"}` and the route named. |
| `DiskFull` | `df -h`, `du -sh /opt/weaveling/builds`, `docker system df`. |
| `CertificateExpiring` | `sudo weaveling-compose logs caddy` for why renewing fails; Caddy keeps trying. |
| `BuildsMixed` | A deployment stopped half way: `/opt/weaveling/rollout.log`. |
| `WatchLinkDown`, `TargetDown`, `LogsDropped` | `wg show` on both boxes, then `systemctl status wg-quick@wg0`. |
| `AlertMailsFailing` | Alertmanager's logs on the monitoring box, and the Resend key. |

## Maintenance

For planned work on the server, *Actions*, *maintenance*, *Run workflow* with *on* makes `app.weaveling.de` show a page saying that Weaveling is being maintained, with *off* the app again. The workflow asks `deploy.sh` over the deploy key to create or remove `/opt/weaveling/switches/maintained`, and Caddy shows the page for as long as that file is there, even with every instance stopped. The API answers 503 meanwhile, and so does a deployment's smoke check, so a deployment fails while the page is shown. The homepage stays.

The page, and the one shown when no instance answers, are `homepage/static/standing/`, one file per language, picked by the browser's language as the homepage is. They are served from the homepage's files, so a change to them goes out with the homepage.

## The first operator

While there is no operator, every instance draws a new code when it starts and replaces the one before. So only the instance started last shows the code that works. Each restart, a rolling deployment's too, makes the codes logged before it useless. This finds the newest code in the logs of both instances:

```sh
sudo weaveling-compose logs --no-log-prefix instance-a instance-b | grep "open /setup" | sort | tail -1
```

Open `/setup` with a verified account and enter it.
