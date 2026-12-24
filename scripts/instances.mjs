// Two instances of the service behind one address, as a deployment runs them:
// on a PostgreSQL of their own and one NATS stream, each given the same secrets.
// It builds the service and its client once, starts the PostgreSQL of the
// compose profile `instances`, then both instances at once, and once both
// answer, hands each request and each socket to the next of them in turn at
// http://127.0.0.1:3200. It balances itself rather than through the profile's
// nginx, as Docker Desktop's way into a container stalls under the browser
// tests' load. It stops the instances when it is stopped.

import { spawn, spawnSync } from "node:child_process";
import http from "node:http";
import net from "node:net";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const target = process.env.CARGO_TARGET_DIR ?? resolve(root, "target");
const binary = resolve(
  target,
  "debug",
  process.platform === "win32" ? "weaveling-instance.exe" : "weaveling-instance",
);
const ports = [3201, 3202];
const balancedAt = 3200;

function run(command, args) {
  const ran = spawnSync(command, args, { cwd: root, stdio: "inherit", shell: false });
  if (ran.status !== 0) {
    console.error(`${command} ${args.join(" ")} failed`);
    process.exit(ran.status ?? 1);
  }
}

run("docker", [
  "compose",
  "--profile",
  "instances",
  "up",
  "-d",
  "--wait",
  "--force-recreate",
  "postgres-instances",
]);
run("cargo", ["leptos", "build", "--split", "--project", "weaveling"]);

const shared = {
  ...process.env,
  WEAVELING_CONFIG: resolve(root, "clients/web/e2e/weaveling.toml"),
  WEAVELING_DATABASE_URL: "postgres://weaveling:weaveling@127.0.0.1:5433/weaveling",
  WEAVELING_TRANSPORT: "nats",
  WEAVELING_NATS_URL: process.env.NATS_URL ?? "nats://127.0.0.1:4222",
  WEAVELING_NATS_ROOT: `fixture_e2e_instances_${Date.now()}`,
  // A key for tests alone, written here for anyone to read.
  WEAVELING_PASSKEY_SEALING_KEY: "5ea1000000000000000000000000000000000000000000000000000000005ea1",
};

const instances = ports.map((port) =>
  spawn(binary, [], {
    cwd: root,
    stdio: "inherit",
    env: { ...shared, WEAVELING_LISTEN: `127.0.0.1:${port}` },
  }),
);

function stop() {
  for (const instance of instances) {
    instance.kill();
  }
}

for (const signal of ["SIGINT", "SIGTERM"]) {
  process.on(signal, () => {
    stop();
    process.exit(0);
  });
}

for (const instance of instances) {
  instance.on("exit", (code) => {
    console.error(`an instance stopped with ${code}`);
    stop();
    process.exit(code ?? 1);
  });
}

const healthy = (port) =>
  new Promise((answered) => {
    http
      .get({ host: "127.0.0.1", port, path: "/api/service/health" }, (answer) => {
        answer.resume();
        answered(answer.statusCode === 200);
      })
      .on("error", () => answered(false));
  });

while (!(await Promise.all(ports.map(healthy))).every(Boolean)) {
  await new Promise((waited) => setTimeout(waited, 500));
}

let turn = 0;
const nextPort = () => ports[turn++ % ports.length];

const balancer = http.createServer((asked, answering) => {
  const handedOn = http.request(
    {
      host: "127.0.0.1",
      port: nextPort(),
      method: asked.method,
      path: asked.url,
      headers: asked.headers,
    },
    (answer) => {
      answering.writeHead(answer.statusCode ?? 502, answer.headers);
      answer.pipe(answering);
    },
  );
  handedOn.on("error", () => {
    if (!answering.headersSent) {
      answering.writeHead(502);
    }
    answering.end();
  });
  asked.pipe(handedOn);
});

balancer.on("upgrade", (asked, socket, head) => {
  const instance = net.connect(nextPort(), "127.0.0.1", () => {
    const lines = [`${asked.method} ${asked.url} HTTP/${asked.httpVersion}`];
    for (let at = 0; at < asked.rawHeaders.length; at += 2) {
      lines.push(`${asked.rawHeaders[at]}: ${asked.rawHeaders[at + 1]}`);
    }
    instance.write(`${lines.join("\r\n")}\r\n\r\n`);
    instance.write(head);
    instance.pipe(socket);
    socket.pipe(instance);
  });
  instance.on("error", () => socket.destroy());
  socket.on("error", () => instance.destroy());
});

balancer.listen(balancedAt, "127.0.0.1", () => {
  console.log(`two instances answer at http://127.0.0.1:${balancedAt}`);
});
