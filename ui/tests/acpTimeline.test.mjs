import { test } from "node:test";
import assert from "node:assert/strict";
import { normalizeResponse, upsertTool, activityOf, categoryOf, validationExit, validationResults, turnSegments, aggregateTurn, conversationRows, countVisibleRows, historyWindowEnd, historyWindowStart, readingMarkIndex, turnMarks, turnStartFor } from "../src/lib/acpTimeline.ts";
import { changedFiles, previewDiff } from "../src/lib/acpDiff.ts";

const kinds = (rows) => rows.map(r => r.kind === "turn" ? "TURN" : r.entry.role === "agent" || r.entry.role === "user" ? `${r.entry.role}:${r.entry.text}` : r.entry.role);

test("scrolling within a message measures only its boundaries, never unloaded entries", () => {
  const marks = Array.from({ length: 10_000 }, (_, n) => ({ i: n * 3 }));
  const measured = [];
  const read = (previous, line) => readingMarkIndex(marks, previous, 27000, 27060, i => {
    assert.ok(i >= 27000 && i < 27060);
    measured.push(i);
    return i <= line;
  });
  assert.equal(read(9004, 27014), 9004);
  assert.deepEqual(measured, [27012, 27015]);
  assert.equal(read(9004, 27045), 9015);
  assert.equal(read(9015, 27000), 9000);
  assert.equal(read(-1, 26999), 8999);
  assert.equal(read(9999, 28000), 9019);
  assert.equal(readingMarkIndex(marks, 0, 0, 24, () => false), 0);
  assert.equal(readingMarkIndex([], -1, 0, 0, () => false), -1);
});

test("tool updates merge by toolCallId within the turn and never duplicate", () => {
  const entries = [];
  const add = (id, kind = "read") => upsertTool(entries, 0, {toolCallId: id, kind});
  // An update that arrives before its tool_call creates the call; the tool_call then fills it.
  upsertTool(entries, 0, {toolCallId:"early", status:"in_progress"});
  upsertTool(entries, 0, {sessionUpdate:"tool_call", toolCallId:"early", kind:"execute", title:"npm test", status:null});
  add("a"); add("b");
  upsertTool(entries, 0, {toolCallId:"a", kind:null, status:"failed", rawOutput:"missing"});
  upsertTool(entries, 0, {toolCallId:"b", status:"completed"});
  upsertTool(entries, 0, {toolCallId:"b", status:"completed"});
  assert.equal(entries.length, 3);
  assert.deepEqual(entries[0].tool, {toolCallId:"early", status:"in_progress", kind:"execute", title:"npm test"});
  assert.equal(entries[1].tool.kind, "read");
  assert.equal(entries[1].tool.status, "failed");
  // A new turn owns its own tool call ids.
  const next = entries.length;
  upsertTool(entries, next, {toolCallId:"a", status:"pending"});
  assert.equal(entries[1].tool.status, "failed");
  assert.equal(entries[next].tool.status, "pending");
});

test("100 tool calls in one turn render as one activity summary", () => {
  const entries = [{role:"user", text:"go"}];
  for (let n = 0; n < 100; n++) upsertTool(entries, 1, {toolCallId:`t${n}`, kind:["read","execute","search","edit"][n % 4], status:"completed"});
  entries.push({role:"agent", text:"done"}, {role:"execution", start:1, duration:64000, status:"done"});
  const segments = turnSegments(entries);
  const rows = conversationRows(entries, segments, {scope:"thread"});
  assert.deepEqual(kinds(rows), ["user:go", "TURN", "agent:done", "execution"]);
  const turn = rows[1].turn;
  assert.equal(turn.items.length, 100);
  assert.equal(turn.categories.reading.length, 25);
  assert.equal(turn.categories.executing.length, 25);
  assert.equal(turn.categories.searching.length, 25);
  assert.equal(turn.categories.editing.length, 25);
  assert.equal(turn.key, "thread:1");
  assert.equal(turn.execution.index, 102);
});

test("alternating read, execute, think, read stays in one turn summary; messages keep their boundaries", () => {
  const entries = [{role:"user", text:"q"}];
  upsertTool(entries, 1, {toolCallId:"r1", kind:"read", status:"completed"});
  entries.push({role:"agent", text:"Looking around"});
  upsertTool(entries, 1, {toolCallId:"x1", kind:"execute", rawInput:{command:"make"}, status:"in_progress"});
  entries.push({role:"thought", text:"Hmm"});
  upsertTool(entries, 1, {toolCallId:"r2", kind:"read", status:"completed"});
  entries.push({role:"system", text:"Permission rejected"});
  const segments = turnSegments(entries, 1);
  const rows = conversationRows(entries, segments, {scope:"s", liveStart:1});
  assert.deepEqual(kinds(rows), ["user:q", "agent:Looking around", "system", "TURN"]);
  const turn = rows.at(-1).turn;
  assert.equal(turn.live, true);
  assert.deepEqual(turn.items.map(i => i.category), ["reading", "executing", "thinking", "reading"]);
  assert.deepEqual(turn.items.map(i => i.index), [1, 3, 4, 5]);
  assert.equal(turn.categories.reading.length, 2);
  assert.equal(turn.running, 1);
  assert.equal(turn.current.tool.toolCallId, "x1");
  // A late update for x1 is merged into the same summary, not appended as a new row.
  upsertTool(entries, 1, {toolCallId:"x1", status:"failed"});
  const again = conversationRows(entries, turnSegments(entries, 1), {scope:"s", liveStart:1});
  assert.equal(again.filter(r => r.kind === "turn").length, 1);
  assert.equal(again.at(-1).turn.failed.length, 1);
  assert.equal(again.at(-1).turn.running, 0);
});

test("live progress stays below the newest reply and keeps its key until completion", () => {
  const entries = [
    {role:"user", text:"question"}, {role:"thought", text:"thinking"}, {role:"agent", text:" "},
  ];
  const liveRows = (from = 0) => conversationRows(entries, turnSegments(entries, 1), {scope:"chat", liveStart:1, from});
  const before = liveRows();
  assert.deepEqual(kinds(before), ["user:question", "agent: ", "TURN"]);

  entries[2].text += "first reply";
  entries.push({role:"thought", text:"still working"}, {role:"agent", text:"second reply"});
  const during = liveRows();
  assert.deepEqual(kinds(during), ["user:question", "agent: first reply", "agent:second reply", "TURN"]);
  assert.equal(during.at(-1).key, before.at(-1).key);
  assert.deepEqual(kinds(liveRows(3)), ["agent:second reply", "TURN"]);

  entries.push({role:"execution", start:1, duration:1000, status:"done"});
  const done = conversationRows(entries, turnSegments(entries), {scope:"chat"});
  assert.deepEqual(kinds(done), ["user:question", "TURN", "agent: first reply", "agent:second reply", "execution"]);
  assert.equal(done[1].key, before.at(-1).key);
});

test("turns are split by user messages and completion records, including report-driven turns", () => {
  const entries = [
    {role:"user", text:"one"}, {role:"thought", text:"t"}, {role:"agent", text:"A1"}, {role:"execution", start:1, duration:1000, status:"done"},
    {role:"report", text:"worker result"}, {role:"tool", tool:{toolCallId:"k", kind:"read", status:"completed"}}, {role:"agent", text:"A2"}, {role:"execution", start:5, duration:2000, status:"done"},
    {role:"user", text:"two"}, {role:"agent", text:"plain answer"}, {role:"execution", start:9, duration:500, status:"cancelled"},
  ];
  const segments = turnSegments(entries);
  assert.deepEqual(segments.map(s => [s.start, s.end]), [[1,4],[4,5],[5,8],[9,11]]);
  const rows = conversationRows(entries, segments, {scope:"x"});
  assert.deepEqual(kinds(rows), ["user:one","TURN","agent:A1","execution","report","TURN","agent:A2","execution","user:two","TURN","agent:plain answer","execution"]);
  // Pagination inside a turn still aggregates the whole turn and keeps its summary.
  const paged = conversationRows(entries, segments, {scope:"x", from:6});
  assert.deepEqual(kinds(paged), ["TURN","agent:A2","execution","user:two","TURN","agent:plain answer","execution"]);
  assert.equal(paged[0].turn.items.length, 1);
  // One rail marker per user message and per turn (its final assistant message).
  assert.deepEqual(turnMarks(entries, segments).map(m => `${m.user ? "u" : "a"}${m.i}`), ["u0","a2","a6","u8","a9"]);
});

test("a live turn without events still renders a single working summary", () => {
  const entries = [{role:"user", text:"hi"}];
  const segments = turnSegments(entries, 1);
  const rows = conversationRows(entries, segments, {scope:"s", liveStart:1});
  assert.deepEqual(kinds(rows), ["user:hi", "TURN"]);
  assert.equal(rows[1].turn.live, true);
  // Separate sessions use separate keys.
  assert.notEqual(aggregateTurn(entries, segments[0], "a").key, aggregateTurn(entries, segments[0], "b").key);
});

test("tools with image output stay inline; message chunks carry provider ids", () => {
  const entries = [{role:"user", text:"shot"}, {role:"tool", tool:{toolCallId:"i", kind:"other", content:[{type:"content", content:{type:"image", mimeType:"image/png", data:"AAAA"}}]}}];
  const rows = conversationRows(entries, turnSegments(entries), {});
  assert.deepEqual(kinds(rows), ["user:shot", "TURN", "tool"]);
  assert.deepEqual(normalizeResponse({sessionUpdate:"agent_message_chunk",messageId:"m",content:{type:"text",text:"Hi"}}), {role:"agent",text:"Hi",id:"m"});
  assert.equal(normalizeResponse({sessionUpdate:"extension"}), undefined);
  assert.equal(normalizeResponse({sessionUpdate:"tool_call",toolCallId:"v2"}, 2), undefined);
});

test("categories and validation results use only reported data", () => {
  assert.equal(activityOf({kind:"execute",rawInput:{cmd:"/bin/bash -lc 'npm --prefix ui run build'"}}), "validating");
  assert.equal(categoryOf({kind:"execute",rawInput:{cmd:"npm test"}}), "executing");
  assert.equal(categoryOf({kind:"execute",rawInput:{command:"rg foo"}}), "searching");
  assert.equal(categoryOf({kind:"execute",rawInput:{command:"ls -la"}}), "searching");
  assert.equal(categoryOf({kind:"think"}), "thinking");
  assert.equal(categoryOf({kind:"fetch"}), "reading");
  const tool = {kind:"execute",rawInput:{command:["npm","run","typecheck"]}, rawOutput:{exit_code:2}};
  assert.equal(validationExit(tool),2);
  assert.equal(validationExit({status:"completed"}),undefined);
  const results = validationResults([tool, {kind:"execute",rawInput:{command:"cargo test"},status:"completed"}, {kind:"execute",rawInput:{command:"cargo check"},rawOutput:{exitCode:0}}]);
  assert.deepEqual(results.map(r => r.passed), [false, undefined, true]);
});

test("diff counts exclude unchanged lines, failed edits, and intermediate snapshots", () => {
  const edit = (oldText,newText,status = "completed") => ({status, content:[{type:"diff",path:"a",oldText,newText}]});
  const changes = changedFiles([edit("one\ntwo\nthree\n","1\ntwo\n3\n"), edit("1\ntwo\n3\n","1\ntwo\nthree\n"), edit("","no","failed")]);
  const previews = changes.get("a").map(previewDiff);
  assert.equal(previews.length,1);
  assert.equal(previews[0].added,1);
  assert.equal(previews[0].removed,1);
  const created = previewDiff({oldText:null,newText:"a\nb\n"});
  assert.equal(created.added,2);
  assert.equal(created.removed,0);
});

test("historyWindowStart counts visible rows and aligns to turn and user prompt boundaries", () => {
  // Single massive turn (120 tool calls + thoughts) should not trigger false pagination.
  const singleTurn = [{ role: "user", text: "big task" }];
  for (let n = 0; n < 120; n++) {
    singleTurn.push({ role: "thought", text: `step ${n}` });
    upsertTool(singleTurn, 1, { toolCallId: `t${n}`, kind: "read", status: "completed" });
  }
  singleTurn.push({ role: "agent", text: "all done" }, { role: "execution", start: 1, duration: 15000, status: "done" });
  const singleSegs = turnSegments(singleTurn);
  assert.equal(countVisibleRows(singleTurn, singleSegs), 4);
  assert.equal(historyWindowStart(singleTurn, singleSegs, singleTurn.length, 24), 0);

  // Multi-turn history: 10 turns × (user + 12 tools + agent + execution) = 4 visible rows per turn.
  const entries = [];
  const turnStarts = [];
  for (let k = 0; k < 10; k++) {
    turnStarts.push(entries.length);
    entries.push({ role: "user", text: `q${k}` });
    const start = entries.length;
    for (let t = 0; t < 12; t++) upsertTool(entries, start, { toolCallId: `t${k}_${t}`, kind: "read", status: "completed" });
    entries.push({ role: "agent", text: `a${k}` }, { role: "execution", start, duration: 1000, status: "done" });
  }
  const segs = turnSegments(entries);
  assert.equal(countVisibleRows(entries, segs), 40);

  // Initial page of 12 visible rows -> last 3 full turns (turns 7, 8, 9).
  const p1 = historyWindowStart(entries, segs, entries.length, 12);
  assert.equal(p1, turnStarts[7]);
  assert.equal(entries[p1].role, "user");
  assert.equal(entries[p1].text, "q7");

  // Lazy-load next batch of 12 visible rows -> turns 4, 5, 6.
  const p2 = historyWindowStart(entries, segs, p1, 12);
  assert.equal(p2, turnStarts[4]);
  assert.equal(entries[p2].text, "q4");

  // Lazy-load next batch -> turns 1, 2, 3.
  const p3 = historyWindowStart(entries, segs, p2, 12);
  assert.equal(p3, turnStarts[1]);

  // Final batch reaches index 0.
  const p4 = historyWindowStart(entries, segs, p3, 12);
  assert.equal(p4, 0);

  // Non-multiple targetRows keeps the top turn paired with its user prompt.
  const oddStart = historyWindowStart(entries, segs, entries.length, 3);
  assert.equal(oddStart, turnStarts[9]);
  assert.equal(entries[oddStart].role, "user");

  // turnStartFor aligns an agent reply inside a turn back to its preceding user message.
  const agentIdxInTurn2 = turnStarts[2] + 13;
  assert.equal(entries[agentIdxInTurn2].role, "agent");
  assert.equal(turnStartFor(entries, segs, agentIdxInTurn2), turnStarts[2]);
});

test("a very long turn is windowed in stable pages and can be paged back to its start", () => {
  const entries = [{ role: "user", text: "go" }];
  const starts = new Set();
  for (let n = 1; n <= 200; n++) {
    entries.push({ role: "agent", text: `m${n}` });
    const start = historyWindowStart(entries, turnSegments(entries, 1), entries.length, 24, 1);
    starts.add(start);
    assert.ok(entries.length - start <= 49);
  }
  assert.ok(starts.size <= 8);
  const segments = turnSegments(entries, 1);
  let from = entries.length, pages = 0;
  while (from > 0) {
    const next = historyWindowStart(entries, segments, from, 24, 1);
    assert.ok(next < from);
    from = next;
    pages++;
  }
  assert.ok(pages <= 10);
  const cut = historyWindowStart(entries, segments, entries.length, 24, 1);
  const rows = conversationRows(entries, segments, { from: cut, liveStart: 1 });
  // Reading forward from the start also reaches the end in bounded windows.
  let start = 0, end = historyWindowEnd(entries, segments, 0, 72, 1), steps = 0;
  while (end < entries.length) {
    assert.ok(end - start <= 146);
    const next = historyWindowStart(entries, segments, end, 48, 1);
    assert.ok(next > start && next < end);
    start = next;
    end = historyWindowEnd(entries, segments, start, 72, 1);
    assert.ok(++steps < 10);
  }
  // The working status stays last, after the newest message.
  assert.equal(rows.at(-1).kind, "turn");
  assert.ok(rows.length <= 50);
});
