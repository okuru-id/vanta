import { test } from "node:test";
import assert from "node:assert/strict";
import { registerHooks } from "node:module";

// Use the real confirmation state and tab tree without mounting a Tauri window.
const mocks = {
  master: "export const locked = {value:false}",
  i18n: "export const t = id => id",
  theme: `export const mode={value:"dark"},fontSize={value:"md"},setMode=v=>mode.value=v,setFontSize=v=>fontSize.value=v`,
  terminal: "export const termConfig={fontSize:14},TERMINAL_FONT_SIZES=[14,16]",
};
const hooks = registerHooks({
  resolve(specifier, context, next) {
    if (!specifier.startsWith("@/lib/")) return next(specifier, context);
    const name = specifier.slice(6);
    const url = mocks[name] ? "data:text/javascript," + encodeURIComponent(mocks[name]) : new URL("../src/lib/" + name + ".ts", import.meta.url).href;
    return { url, shortCircuit: true };
  },
});
const { runOperation, terminalBuffers } = await import("../src/lib/operations.ts");
const { newTab, paneSessions } = await import("../src/lib/split.ts");
const { question, answer } = await import("../src/lib/confirm.ts");
hooks.deregister();

function setup() {
  const tabs = [newTab("", "Local"), newTab("ssh-id", "SSH")];
  const context = { current: {value:tabs[0].key}, notifications:{value:true}, sound:{value:false} };
  const call = (tool, params, expires = Date.now()+5000) =>
    runOperation({tool, params, expires}, tabs, key => tabs.splice(tabs.findIndex(t => t.key === key),1), context);
  return {tabs, call};
}

test("terminal commands require approval and stay bound to the same SSH session", async () => {
  const {tabs,call} = setup();
  const {key:tab,pane} = tabs[1];
  const args = {tab,command:"pwd"};
  const sent = [];
  terminalBuffers.set(pane, {send: cmd => sent.push(cmd),read: lines => String(lines)});
  paneSessions.set(pane, 7);
  await assert.rejects(call("terminal_command",args));
  await assert.rejects(call("ssh_command",args,0));
  const cancelled = call("ssh_command",args);
  assert.match(question.value.description,/pwd/);
  answer(false);
  await assert.rejects(cancelled);
  const stale = call("ssh_command",args);
  paneSessions.set(pane, 8);
  answer(true);
  await assert.rejects(stale);
  assert.deepEqual(sent,[]);
  const approved = call("ssh_command",args);
  answer(true);
  await approved;
  assert.deepEqual(sent,["pwd"]);
  const read = call("terminal_read",{tab,lines:20});
  answer(true);
  assert.equal((await read).output,"20");
});

test("manage tabs and change only approved settings", async () => {
  const {tabs,call} = setup();
  const allow = (tool,args) => { const pending = call(tool,args); answer(true); return pending; };
  const {tab} = await allow("terminal_open",{name:"New"});
  assert.equal((await allow("terminal_split",{tab})).panes.length,2);
  assert.equal((await allow("terminal_rename",{tab,name:"Renamed"})).name,"Renamed");
  await allow("terminal_close",{tab});
  assert.equal(tabs.length,2);
  const cancel = call("settings_set",{mode:"light"});
  answer(false);
  await assert.rejects(cancel);
  assert.equal((await call("settings_get",{})).mode,"dark");
  assert.equal((await allow("settings_set",{terminal_font_size:16})).terminal_font_size,16);
});
