# Serving weaveling.de

The app is served at `app.weaveling.de`, and `weaveling.de` is the site in `homepage/` that introduces it, served by Caddy itself. The site is built with Zola into an image of its own, `ghcr.io/<owner>/weaveling-homepage`; to see it locally, run `docker run --rm -p 1111:1111 -v ${PWD}/homepage:/site -w /site ghcr.io/getzola/zola:v0.23.6 serve -i 0.0.0.0 -u http://localhost` and open http://localhost:1111. Both names need a DNS record pointing to the server, an A record and, if the server has IPv6, an AAAA record.

The image carries its own `compose.yaml`, `Caddyfile`, `weaveling.toml` and `rollout.sh`, so a deployment takes them from the image it runs. Only `deploy.sh` and `compose.sh` are put on the server by hand: `deploy.sh` is the one command the deploy key may run, and `compose.sh` runs Compose with the server's settings. `deploy.sh` takes one way at a time: it waits for a lock on `/opt/weaveling/.deploying`, so the deployment, the homepage and the maintenance switch, each with its own concurrency group on GitHub, never change the server at once and never cancel each other. It only checks what it is asked, pulls the image and hands over to the `rollout.sh` inside it, which does the rest; so a change to how the app is rolled out needs no new script on the server. The workflow `.github/workflows/deploy.yml` builds the image once `check` passed on `main`, pushes it to the GitHub Container Registry and runs `deploy.sh` over SSH, *rolling* unless *afresh* is picked by hand. The homepage goes its own way: `.github/workflows/homepage.yml` runs on every push to `main` that changes `homepage/`, builds its image in a minute and runs `deploy.sh` as *homepage*, which only swaps the files Caddy serves. `check` skips pushes that change nothing but the homepage. Both packages must be public, so that the server can pull them without logging in.

Each build of the client is named by a hash of its files, which the image holds in `/usr/share/weaveling/site/build`, with the time it was built in `built-at` beside it. Before the instances are replaced, `rollout.sh` copies the build's `pkg`, `js`, `start.js` and `catalogue` into `/opt/weaveling/builds/<build>`, and Caddy serves them at `/b/<build>/`, cached for good. The page loads the client from there, so a tab opened before a deployment keeps loading the files of its own build. The page and the live socket both name the build, so a tab running an earlier one offers to reload. The 20 builds deployed last are kept; `rollout.sh` removes older ones after a deployment went through. `du -sh /opt/weaveling/builds` tells how much room they take.

## The server, once

On Ubuntu 26.04, as root first, then as an admin user of your own:

1. **An admin user:** `adduser <you>`, `usermod -aG sudo <you>`, and your own key with a passphrase in `/home/<you>/.ssh/authorized_keys`. Try logging in with it and `sudo -v` before going on.
2. **SSH:** a file `/etc/ssh/sshd_config.d/00-hardening.conf` with `Port <ssh port>`, `PasswordAuthentication no`, `KbdInteractiveAuthentication no` and `PermitRootLogin no`. The `00-` makes it win over the files the image brings. Check with `sshd -t` and `sshd -T`. Ubuntu starts SSH through `ssh.socket`, so a new port needs `systemctl daemon-reload` and `systemctl restart ssh.socket ssh.service`. Keep a session open until a new one gets in.
3. **Firewall:** `ufw default deny incoming`, `ufw allow <ssh port>/tcp`, `ufw allow 80/tcp`, `ufw allow 443`, `ufw enable`. Docker publishes past ufw, so publish nothing else in the Compose file but the exporters, which listen only on the WireGuard address (see [Monitoring](#monitoring-once)).
4. **Docker** Engine and its Compose plugin, from Docker's apt repository. It starts at boot, and every container has `restart: unless-stopped`.
   The containers log to journald, which keeps logs for 30 days at most, as the privacy page promises: a file `/etc/systemd/journald.conf.d/retention.conf` with `[Journal]`, `MaxRetentionSec=30day`, `MaxFileSec=1day` and `SystemMaxUse=2G`, then `systemctl restart systemd-journald`.
5. **The deploy user:** `adduser --disabled-password --gecos "" deploy`, `usermod -aG docker deploy`. Your admin user stays out of the `docker` group and uses `sudo`.
6. **The scripts:** `install -o root -g root -m 755 deploy.sh /usr/local/bin/weaveling-deploy` and `install -o root -g root -m 755 compose.sh /usr/local/bin/weaveling-compose`, and their folder `install -o deploy -g deploy -m 755 -d /opt/weaveling`. Copy one again only when it changes here, which is seldom.
7. **The deploy key:** a new key pair for the workflow alone, with **no passphrase**, since the workflow cannot type one. Its public key goes in `~deploy/.ssh/authorized_keys` as `command="/usr/local/bin/weaveling-deploy",restrict ssh-ed25519 AAAA…`. Try it with `ssh -p <ssh port> -i <key> -o IdentitiesOnly=yes -o BatchMode=yes deploy@<host> whoami`: it must answer `refused: expected …` without asking for anything.
8. **The secrets,** in `/etc/weaveling` (`install -o deploy -g deploy -m 700 -d /etc/weaveling`):
   - `weaveling.env`, mode 600, owned by deploy, holding only `POSTGRES_PASSWORD=…` and `WATCHED_AT=10.77.0.1`, the app box's WireGuard address; every other setting is in `weaveling.toml` here in the repository;
   - `resend.key`, `totp.key`, `address.key`, `passkey_sealing.key`, the last three each from `openssl rand -hex 32`, mode 400 and owned by uid 10001, who runs the instances: `chown 10001:10001 /etc/weaveling/*.key`. The Resend key is best one with sending access to `weaveling.de` only.

   Keep a copy of all five somewhere safe. Without `address.key` and `passkey_sealing.key`, what the database holds sealed with them cannot be read again.

## Monitoring, once

A second, small box (Debian 13 at netcup, hardened like steps 1 to 3 above) watches the app box from outside. The two talk through WireGuard: the app box is `10.77.0.1`, the monitoring box `10.77.0.2`. On the app box, `node-exporter`, `cadvisor`, `postgres-exporter` and `nats-exporter` from the Compose file listen on `10.77.0.1` only, on ports 9100, 9101, 9187 and 7777, and so does `health-prober` on 9115, which asks each instance's health check from inside, as Caddy hides which instance answers. Only the app box takes connections on the tunnel's port; the monitoring box opens the tunnel and keeps it open.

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

The monitoring box runs `monitoring/`: Prometheus, which keeps 30 days, Alertmanager, which mails through Resend, a `blackbox-exporter` asking `https://app.weaveling.de/api/service/health` from outside, and Grafana at `monitoring.weaveling.de` behind Caddy. Caddy asks for a name and password first, then Grafana for its own sign-in. Grafana opens on the dashboard *Weaveling*, whose top row tells whether every target is up, whether Alertmanager is reachable and whether alert mails failed, so a look at it also tells that alerting works. The dashboard is `monitoring/grafana/dashboards/weaveling.json` and cannot be changed in Grafana; to change it, change the file. The limits are in `monitoring/rules.yml`; `docker run --rm -v ${PWD}/deploy/monitoring:/m -w /m --entrypoint promtool prom/prometheus:v3.17.0 test rules rules_test.yml` tests them. Nothing reports when the monitoring box itself is down: whether `monitoring.weaveling.de` answers is looked at by hand.

8. **Docker** on the monitoring box as on the app box, with the same journald retention. A DNS A record for `monitoring.weaveling.de` pointing to it, and an AAAA record only if the box answers on that IPv6 address, as Let's Encrypt tries it first. `ufw allow 80/tcp` and `ufw allow 443`.
9. **A Resend key** with sending access to `weaveling.de` only.
10. **The secrets,** in `/etc/weaveling-monitoring` (`install -o deploy -g deploy -m 700 -d /etc/weaveling-monitoring`, so the deployment can read `monitoring.env`): `resend.key`, mode 400 and owned by `nobody`, who runs Alertmanager: `chown nobody:nogroup /etc/weaveling-monitoring/resend.key`. `grafana_admin.password`, a long random password for Grafana's `admin`, mode 400 and owned by uid 472, who runs Grafana: `chown 472:0`. `watchers.caddy`, mode 644, with the name and password Caddy asks for, the password hashed by `docker run --rm -it caddy:2.11.9-alpine caddy hash-password` (it asks for it):

    ```
    basic_auth {
    	<name> <hash>
    }
    ```

    And `monitoring.env`, mode 600 and owned by deploy, holding `ALERTS_TO=<the address alerts go to>`.
11. **Deployed by GitHub:** the workflow `.github/workflows/monitoring.yml` runs on every push to `main` that changes `deploy/monitoring/`. It checks Prometheus's configuration and rules, Alertmanager's configuration, the Caddyfile and the Compose file, and only then sends the commit over SSH to the box. There `deploy.sh` fetches `deploy/monitoring/` of that commit from GitHub and hands over to the `rollout.sh` in it, which swaps the files in `/opt/weaveling-monitoring` and recreates the containers. The secrets in `/etc/weaveling-monitoring` never pass through GitHub. Once, on the box:
    - `adduser --disabled-password --gecos "" deploy`, `usermod -aG docker deploy`, `chown -R deploy:deploy /opt/weaveling-monitoring`;
    - `install -o root -g root -m 755 deploy.sh /usr/local/bin/weaveling-monitoring-deploy` and `install -o root -g root -m 755 compose.sh /usr/local/bin/weaveling-monitoring-compose`, which is `docker compose` in `/opt/weaveling-monitoring` with the box's settings, so `sudo weaveling-monitoring-compose ps` or `logs`;
    - a new key pair with no passphrase, its public key in `~deploy/.ssh/authorized_keys` as `command="/usr/local/bin/weaveling-monitoring-deploy",restrict ssh-ed25519 AAAA…`;
    - on GitHub an environment `monitoring.weaveling.de`, deployable from `main` only, with `DEPLOY_HOST`, `DEPLOY_PORT`, `DEPLOY_SSH_KEY` and `DEPLOY_KNOWN_HOSTS` as for the app box, but for this box.

    Copy `deploy.sh` or `compose.sh` again only when they change here. A deployment can be started by hand under *Actions*, *monitoring*, *Run workflow*.
12. **Check it:** open https://monitoring.weaveling.de, sign in at Caddy, then as `admin` at Grafana. Once, under *Administration*, *General*, *Default preferences*, pick *Weaveling* as the home dashboard; Grafana keeps that in its volume. Grafana 13 cannot take it from a file: `default_home_dashboard_path` leads to a dashboard it then does not find. The top row is green. Prometheus and Alertmanager themselves are reached only through `ssh -L 9090:localhost:9090 -L 9093:localhost:9093 weaveling-monitoring`, at http://localhost:9090/targets and http://localhost:9093. A test mail: `sudo weaveling-monitoring-compose exec alertmanager amtool alert add Test --annotation=summary="A test, to be ignored" --alertmanager.url=http://localhost:9093` arrives within a minute.
13. **Loki, for the logs:** Loki runs beside Prometheus and keeps the logs 30 days. The app box sends them to it through the tunnel, so it publishes its port on the monitoring box's WireGuard address `10.77.0.2` alone. Before the first deployment with Loki, on the monitoring box:
    - in its `/etc/wireguard/wg0.conf`, under `[Interface]`, the same `raw` rule as on the app box, for its own address:

      ```ini
      PostUp = iptables -t raw -A PREROUTING ! -i %i -d 10.77.0.2 -j DROP
      PreDown = iptables -t raw -D PREROUTING ! -i %i -d 10.77.0.2 -j DROP
      ```

      then `systemctl restart wg-quick@wg0`;
    - Docker after WireGuard, as on the app box: `/etc/systemd/system/docker.service.d/after-wireguard.conf` with `[Unit]`, `Wants=wg-quick@wg0.service` and `After=wg-quick@wg0.service`, then `systemctl daemon-reload`.

    Check it after the deployment: on the app box, `curl -s 10.77.0.2:3100/ready` answers `ready`. From anywhere outside the tunnel, the monitoring box's port 3100 does not answer.
14. **The logs sent to Loki:** `log-shipper` on the app box, Grafana Alloy with `shipping.alloy` from the image, reads the containers' entries from the journal and sends them through the tunnel, each labelled with `box` and its Compose `service`. Caddy writes an access log for both sites as JSON, without the value of a `token` in the query; `Cookie` and `Authorization` it never writes. It reads `/var/log/journal`, so the journal must be kept on disk: `ls /var/log/journal` names a folder. If not, `mkdir -p /var/log/journal` and `systemctl restart systemd-journald`. Its own metrics are published on `WATCHED_AT` at 12345, so Prometheus notices when it stops. In Grafana, *Explore* with *Loki* and `{box="app"}` shows what arrived.

## GitHub, once

- An environment `weaveling.de`, deployable from `main` only, with the secrets `DEPLOY_HOST`, `DEPLOY_PORT`, `DEPLOY_SSH_KEY` and `DEPLOY_KNOWN_HOSTS`. They belong to the environment, not the repository, so only the deploy job sees them.
- `DEPLOY_SSH_KEY` is the whole private key, from `-----BEGIN` to `-----END` and its line break.
- `DEPLOY_KNOWN_HOSTS` is the server's host key with the port in brackets, as ssh looks it up for a port other than 22. On the server: `echo "[<host>]:<ssh port> $(cut -d' ' -f1,2 /etc/ssh/ssh_host_ed25519_key.pub)"`.
- After the first push, the package `weaveling` made public in its settings, so the server pulls it without signing in.

## On the server

`weaveling-compose` is `docker compose` in `/opt/weaveling` with the server's settings and the image deployed last, so for example:

```sh
sudo weaveling-compose ps
sudo weaveling-compose logs -f instance-a
```

## Maintenance

For planned work on the server, *Actions*, *maintenance*, *Run workflow* with *on* makes `app.weaveling.de` show a page saying that Weaveling is being maintained, with *off* the app again. The workflow asks `deploy.sh` over the deploy key to create or remove `/opt/weaveling/switches/maintained`, and Caddy shows the page for as long as that file is there, even with every instance stopped. The API answers 503 meanwhile, and so does a deployment's smoke check, so a deployment fails while the page is shown. The homepage stays.

The page, and the one shown when no instance answers, are `homepage/static/standing/`, one file per language, picked by the browser's language as the homepage is. They are served from the homepage's files, so a change to them goes out with the homepage.

## The first operator

While there is no operator, every instance draws a new code when it starts and replaces the one before. So only the instance started last shows the code that works. Each restart, a rolling deployment's too, makes the codes logged before it useless. This finds the newest code in the logs of both instances:

```sh
sudo weaveling-compose logs --no-log-prefix instance-a instance-b | grep "open /setup" | sort | tail -1
```

Open `/setup` with a verified account and enter it.
