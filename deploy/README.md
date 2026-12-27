# Serving weaveling.de

The app is served at `app.weaveling.de`, and `weaveling.de` is the site in `homepage/` that introduces it, served by Caddy itself. The site is built with Zola into an image of its own, `ghcr.io/<owner>/weaveling-homepage`; to see it locally, run `docker run --rm -p 1111:1111 -v ${PWD}/homepage:/site -w /site ghcr.io/getzola/zola:v0.23.6 serve -i 0.0.0.0 -u http://localhost` and open http://localhost:1111. Both names need a DNS record pointing to the server, an A record and, if the server has IPv6, an AAAA record.

The image carries its own `compose.yaml`, `Caddyfile` and `weaveling.toml`, so a deployment takes them from the image it runs. Only `deploy.sh` and `compose.sh` are put on the server by hand: `deploy.sh` is the one command the deploy key may run, and `compose.sh` runs Compose with the server's settings. The workflow `.github/workflows/deploy.yml` builds the image once `check` passed on `main`, pushes it to the GitHub Container Registry and runs `deploy.sh` over SSH, *rolling* unless *afresh* is picked by hand. The homepage goes its own way: `.github/workflows/homepage.yml` runs on every push to `main` that changes `homepage/`, builds its image in a minute and runs `deploy.sh` as *homepage*, which only swaps the files Caddy serves. `check` skips pushes that change nothing but the homepage. Both packages must be public, so that the server can pull them without logging in.

Each build of the client is named by a hash of its files, which the image holds in `/usr/share/weaveling/site/build`, with the time it was built in `built-at` beside it. Before the instances are replaced, `deploy.sh` copies the build's `pkg`, `js`, `start.js` and `catalogue` into `/opt/weaveling/builds/<build>`, and Caddy serves them at `/b/<build>/`, cached for good. The page loads the client from there, so a tab opened before a deployment keeps loading the files of its own build. The page and the live socket both name the build, so a tab running an earlier one offers to reload. The 20 builds deployed last are kept; `deploy.sh` removes older ones after a deployment went through. `du -sh /opt/weaveling/builds` tells how much room they take.

## The server, once

On Ubuntu 26.04, as root first, then as an admin user of your own:

1. **An admin user:** `adduser <you>`, `usermod -aG sudo <you>`, and your own key with a passphrase in `/home/<you>/.ssh/authorized_keys`. Try logging in with it and `sudo -v` before going on.
2. **SSH:** a file `/etc/ssh/sshd_config.d/00-hardening.conf` with `Port <ssh port>`, `PasswordAuthentication no`, `KbdInteractiveAuthentication no` and `PermitRootLogin no`. The `00-` makes it win over the files the image brings. Check with `sshd -t` and `sshd -T`. Ubuntu starts SSH through `ssh.socket`, so a new port needs `systemctl daemon-reload` and `systemctl restart ssh.socket ssh.service`. Keep a session open until a new one gets in.
3. **Firewall:** `ufw default deny incoming`, `ufw allow <ssh port>/tcp`, `ufw allow 80/tcp`, `ufw allow 443`, `ufw enable`. Docker publishes past ufw, so publish nothing else in the Compose file.
4. **Docker** Engine and its Compose plugin, from Docker's apt repository. It starts at boot, and every container has `restart: unless-stopped`.
   The containers log to journald, which keeps logs for 30 days at most, as the privacy page promises: a file `/etc/systemd/journald.conf.d/retention.conf` with `[Journal]`, `MaxRetentionSec=30day`, `MaxFileSec=1day` and `SystemMaxUse=2G`, then `systemctl restart systemd-journald`.
5. **The deploy user:** `adduser --disabled-password --gecos "" deploy`, `usermod -aG docker deploy`. Your admin user stays out of the `docker` group and uses `sudo`.
6. **The scripts:** `install -o root -g root -m 755 deploy.sh /usr/local/bin/weaveling-deploy` and `install -o root -g root -m 755 compose.sh /usr/local/bin/weaveling-compose`, and their folder `install -o deploy -g deploy -m 755 -d /opt/weaveling`. Copy both scripts again whenever they change here.
7. **The deploy key:** a new key pair for the workflow alone, with **no passphrase**, since the workflow cannot type one. Its public key goes in `~deploy/.ssh/authorized_keys` as `command="/usr/local/bin/weaveling-deploy",restrict ssh-ed25519 AAAA…`. Try it with `ssh -p <ssh port> -i <key> -o IdentitiesOnly=yes -o BatchMode=yes deploy@<host> whoami`: it must answer `refused: expected …` without asking for anything.
8. **The secrets,** in `/etc/weaveling` (`install -o deploy -g deploy -m 700 -d /etc/weaveling`):
   - `weaveling.env`, mode 600, owned by deploy, holding only `POSTGRES_PASSWORD=…`; every other setting is in `weaveling.toml` here in the repository;
   - `resend.key`, `totp.key`, `address.key`, `passkey_sealing.key`, the last three each from `openssl rand -hex 32`, mode 400 and owned by uid 10001, who runs the instances: `chown 10001:10001 /etc/weaveling/*.key`. The Resend key is best one with sending access to `weaveling.de` only.

   Keep a copy of all five somewhere safe. Without `address.key` and `passkey_sealing.key`, what the database holds sealed with them cannot be read again.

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

## The first operator

While there is no operator, every instance draws a new code when it starts and replaces the one before. So only the instance started last shows the code that works. Each restart, a rolling deployment's too, makes the codes logged before it useless. This finds the newest code in the logs of both instances:

```sh
sudo weaveling-compose logs --no-log-prefix instance-a instance-b | grep "open /setup" | sort | tail -1
```

Open `/setup` with a verified account and enter it.
