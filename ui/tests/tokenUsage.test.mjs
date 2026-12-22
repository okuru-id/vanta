import { test } from "node:test";
import assert from "node:assert/strict";
import { registerHooks } from "node:module";

const srcRoot = new URL("../src/", import.meta.url);
const hooks = registerHooks({
  resolve(specifier, context, next) {
    if (specifier.startsWith("@/")) {
      return next(new URL(specifier.slice(2) + ".ts", srcRoot).href, context);
    }
    if (context.parentURL?.endsWith("/lib/db.ts") && specifier.startsWith("./")) {
      return next(specifier + ".ts", context);
    }
    return next(specifier, context);
  },
});
globalThis.addEventListener = () => {};
const { trackTokenSession, tokenTotals, resetTokenUsage, savedAgentContext, savedAgentSession, saveAgentSession } = await import("../src/lib/tokenUsage.ts");
delete globalThis.addEventListener;
hooks.deregister();

async function withMockTauri(t, fn) {
  globalThis.window = { __TAURI_INTERNALS__: { async invoke() { return null; } } };
  t.after(async () => {
    await resetTokenUsage().catch(() => {});
    delete globalThis.window;
  });
  await resetTokenUsage();
  await fn();
}

test("context delta fallback estimates per-prompt tokens when agent only sends usage_update", async (t) => {
  await withMockTauri(t, async () => {
    const session = trackTokenSession("thread-pi", "pi");

    const turn1 = session.startTurn();
    session.recordContext({ used: 1250, size: 128000 });
    turn1.finish();
    turn1.finish(); // idempotent
    assert.equal(turn1.tokens, 1250);
    assert.equal(turn1.estimated, true);

    const turn2 = session.startTurn();
    session.recordContext({ used: 1600, size: 128000 });
    session.recordContext({ used: 2100, size: 128000 });
    turn2.finish();
    assert.equal(turn2.tokens, 850);
    assert.equal(turn2.estimated, true);

    assert.equal(tokenTotals.value.tokens, 2100);
    assert.equal(tokenTotals.value.turns, 2);
  });
});

test("explicit prompt usage takes precedence over context delta fallback", async (t) => {
  await withMockTauri(t, async () => {
    const session = trackTokenSession("thread-claude", "claude");

    const turn = session.startTurn();
    session.recordContext({ used: 3000, size: 200000 });
    turn.record({ input: 2400, output: 350 }, true);
    turn.finish();

    assert.equal(turn.tokens, 2750);
    assert.equal(turn.estimated, false);
    assert.equal(tokenTotals.value.tokens, 2750);
  });
});

test("shrinking or unchanged context (such as /compact) skips fallback estimation", async (t) => {
  await withMockTauri(t, async () => {
    const session = trackTokenSession("thread-compact", "pi");
    session.recordContext({ used: 50000, size: 128000 });

    const compactTurn = session.startTurn();
    session.recordContext({ used: 4200, size: 128000 });
    compactTurn.finish();
    assert.equal(compactTurn.tokens, null);
    assert.equal(compactTurn.estimated, false);

    const noUpdateTurn = session.startTurn();
    session.recordContext({ size: 128000 });
    noUpdateTurn.finish();
    assert.equal(noUpdateTurn.tokens, null);
    assert.equal(noUpdateTurn.estimated, false);

    const nextTurn = session.startTurn();
    session.recordContext({ used: 5100, size: 128000 });
    nextTurn.finish();
    assert.equal(nextTurn.tokens, 900);
    assert.equal(nextTurn.estimated, true);
    assert.equal(tokenTotals.value.tokens, 900);
  });
});

test("context detail merges final counters and prompt continuations without counting updates twice", async t => {
  await withMockTauri(t, async () => {
    const session = trackTokenSession("thread-context", "codex");
    const turn = session.startTurn();
    session.recordContext({ used: 240, size: 2000 });
    turn.record({ input: 30, cacheRead: 20 });
    turn.record({ input: 20, output: 15, total: 55, cacheRead: 20 }, true);
    turn.continuePrompt();
    turn.record({ input: 40, output: 15, total: 65, cacheRead: 10 }, true);
    turn.finish();
    assert.equal(turn.context, 240);
    assert.deepEqual(turn.report, { input: 60, output: 30, total: 120, cacheRead: 30 });
    assert.equal(turn.tokens, 120);
    const next = session.startTurn();
    assert.equal(next.context, undefined);
    session.recordContext({ used: 340 });
    next.finish();
    assert.equal(next.context, 340);
    assert.equal(next.report, undefined);
  });
});

test("per-agent context is kept per thread when switching agents", async (t) => {
  await withMockTauri(t, async () => {
    trackTokenSession("thread-switch", "pi").recordContext({ used: 1200, size: 128000 });
    saveAgentSession("thread-switch", "pi", {
      turns: 2, points: [{ turn: 1, used: 1200 }, { turn: 2, used: 1200 }],
      characters: { messages: 10 }, cacheRead: 0, cacheInput: 0,
    });
    trackTokenSession("thread-switch", "claude").recordContext({ used: 500, size: 200000 });

    assert.deepEqual(savedAgentContext("thread-switch", "pi"), { used: 1200, size: 128000 });
    assert.deepEqual(savedAgentContext("thread-switch", "claude"), { used: 500, size: 200000 });
    assert.equal(savedAgentContext("thread-switch", "unknown"), undefined);
    assert.equal(savedAgentContext("thread-other", "pi"), undefined);
    assert.equal(savedAgentSession("thread-switch", "pi").turns, 2);
    assert.equal(savedAgentSession("thread-switch", "claude"), undefined);

    // Giliran baru agent yang sama melanjutkan statistik yang dipulihkan.
    saveAgentSession("thread-switch", "pi", {
      ...savedAgentSession("thread-switch", "pi"), turns: 3,
    });
    assert.equal(savedAgentSession("thread-switch", "pi").turns, 3);
  });
});
