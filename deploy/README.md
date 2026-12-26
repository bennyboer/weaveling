# Serving weaveling.de

The app is served at `app.weaveling.de`, and `weaveling.de` is the page in `homepage/` that introduces it, served by Caddy itself. Both names need a DNS record pointing to the server.

The image carries its own `compose.yaml`, `Caddyfile`, `weaveling.toml` and the homepage, so a deployment takes them from the image it runs. Only `deploy.sh` is put on the server by hand, since it is the one command the deploy key may run. The workflow `.github/workflows/deploy.yml` builds the image once `check` passed on `main`, pushes it to the GitHub Container Registry and runs `deploy.sh` over SSH, *rolling* unless *afresh* is picked by hand.

## The server, once

On Ubuntu, with Docker Engine and its Compose plugin installed:

1. **SSH:** in `/etc/ssh/sshd_config`, a `Port` other than 22, `PasswordAuthentication no`, `PermitRootLogin no`.
2. **Firewall:** `ufw allow <ssh port>/tcp`, `ufw allow 80/tcp`, `ufw allow 443`, `ufw enable`. Docker publishes past ufw, so publish nothing else in the Compose file.
3. **The deploy user:** `adduser --disabled-password deploy`, `usermod -aG docker deploy`.
4. **The script:** `install -o root -g root -m 755 deploy.sh /usr/local/bin/weaveling-deploy`, and its folder `install -o deploy -m 755 -d /opt/weaveling`.
5. **The key:** a new key pair for the workflow alone, its public key in `~deploy/.ssh/authorized_keys` as `command="/usr/local/bin/weaveling-deploy",restrict ssh-ed25519 AAAA…`.
6. **The secrets,** in `/etc/weaveling` (`install -o deploy -m 700 -d /etc/weaveling`):
   - `weaveling.env`, mode 600, owned by deploy, holding only `POSTGRES_PASSWORD=…`; every other setting is in `weaveling.toml` here in the repository;
   - `resend.key`, `totp.key`, `address.key`, `passkey_sealing.key`, the last three each from `openssl rand -hex 32`, mode 400 and owned by uid 10001, who runs the instances: `chown 10001 /etc/weaveling/*.key`.

## GitHub, once

- An environment `weaveling.de`, deployable from `main` only, with the secrets `DEPLOY_HOST`, `DEPLOY_PORT`, `DEPLOY_SSH_KEY` (the private key) and `DEPLOY_KNOWN_HOSTS` (`ssh-keyscan -p <port> <host>`, checked against the server's own keys).
- After the first push, the package `weaveling` made public in its settings, so the server pulls it without signing in.

## The first operator

While there is no operator, every instance draws a new code when it starts and replaces the one before. So only the instance started last shows the code that works. Each restart, a rolling deployment's too, makes the codes logged before it useless. This finds the newest code in the logs of both instances:

```sh
docker compose logs --no-log-prefix instance-a instance-b | grep "open /setup" | sort | tail -1
```

Open `/setup` with a verified account and enter it.
