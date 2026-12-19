import { test } from "node:test";
import assert from "node:assert/strict";
import { dockerPorts } from "../src/lib/dockerPorts.ts";

test("published ports come first and duplicate wildcard bindings collapse", () => {
  assert.deepEqual(dockerPorts("33060/tcp, 0.0.0.0:3308->3306/tcp, [::]:3308->3306/tcp"), [
    { mapping: "3308 → 3306", protocol: "TCP", published: true },
    { mapping: "33060", protocol: "TCP", published: false },
  ]);
});

test("keeps protocols, ranges and specific interfaces distinct", () => {
  const ports = dockerPorts("127.0.0.1:80->80/tcp, [::1]:80->80/tcp, 80->80/udp, 100-102->200-202/tcp");
  assert.equal(ports.length, 4);
  assert.equal(ports[2].protocol, "UDP");
  assert.equal(ports[3].mapping, "100-102 → 200-202");
});

test("handles empty and unfamiliar entries", () => {
  assert.deepEqual(dockerPorts(""), []);
  assert.equal(dockerPorts("other")[0].mapping, "other");
});
