import assert from "node:assert/strict";
import test from "node:test";

import { createSmartTokenPlugin, formatEnforcementContext, PLUGIN_ID } from "./index.js";

const onlineStatus = {
  name: "SmartToken",
  version: "0.2.0",
  root: "D:/coding/SmartToken",
  routes: 13,
  paused: false,
  runtime: { server: "running" },
};

function mockCtx() {
  const handlers = {};
  const ctx = {
    session: {
      hook: async (name, fn) => {
        handlers[name] = fn;
        return { dispose() {} };
      },
    },
  };
  return { ctx, handlers };
}

test("injects enforcement context when SmartToken is on", async () => {
  const fetchFn = async (url) => {
    if (url.endsWith("/api/v1/status")) return { ok: true, json: async () => onlineStatus };
    if (url.endsWith("/api/v1/recall")) {
      return {
        ok: true,
        json: async () => ({
          hits: [
            {
              score: 0.9,
              route: {
                id: "rt-1",
                problem_sig: "Test route",
                status: "verified",
                verify_cmd: "cargo test",
                body: "Do the thing",
              },
            },
          ],
        }),
      };
    }
    return { ok: false };
  };
  const { ctx, handlers } = mockCtx();
  const plugin = createSmartTokenPlugin({ fetchFn });
  assert.equal(plugin.id, PLUGIN_ID);
  await plugin.setup(ctx);
  await handlers.prompt({ sessionID: "s1", prompt: { text: "fix cors" } });
  const system = [];
  await handlers.context({ sessionID: "s1", system });
  assert.equal(system.length, 1);
  assert.match(system[0].text, /SmartToken enforcement \(ON\)/);
  assert.match(system[0].text, /Test route/);
  assert.match(system[0].text, /report_outcome/);
});

test("no-op when SmartToken is paused or unreachable", async () => {
  const pausedFetch = async () => ({
    ok: true,
    json: async () => ({ ...onlineStatus, paused: true }),
  });
  const { ctx, handlers } = mockCtx();
  const plugin = createSmartTokenPlugin({ fetchFn: pausedFetch });
  await plugin.setup(ctx);
  await handlers.prompt({ sessionID: "s2", prompt: { text: "x" } });
  const system = [];
  await handlers.context({ sessionID: "s2", system });
  assert.equal(system.length, 0);

  const offlineFetch = async () => {
    throw new Error("offline");
  };
  const second = mockCtx();
  const plugin2 = createSmartTokenPlugin({ fetchFn: offlineFetch });
  await plugin2.setup(second.ctx);
  await second.handlers.prompt({ sessionID: "s3", prompt: { text: "x" } });
  const system2 = [];
  await second.handlers.context({ sessionID: "s3", system: system2 });
  assert.equal(system2.length, 0);
});

test("format is bounded and keeps route metadata", () => {
  const text = formatEnforcementContext(onlineStatus, {
    hits: [{ score: 1, route: { id: "rt-a", problem_sig: "A", status: "verified", body: "x".repeat(5000) } }],
  });
  assert.ok(text.length <= 2400);
  assert.match(text, /rt-a/);
});
