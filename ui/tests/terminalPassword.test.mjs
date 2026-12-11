import test from "node:test";
import assert from "node:assert/strict";
import { terminalPasswordPrompt, passwordRequests, dismissPasswordRequest } from "../src/lib/terminalPassword.ts";

function buffer(rows, type = "normal", cursorX = rows.at(-1).length) {
  return {
    type, baseY: 0, cursorY: rows.length - 1, cursorX,
    getLine(i) {
      return { isWrapped: i > 0, translateToString: (_, from = 0, to) => rows[i].slice(from, to) };
    },
  };
}

test("detects interactive password prompts, including wrapped SSH key paths", () => {
  for (const prompt of ["Password: ", "[sudo] password for jane: ", "[sudo: authenticate] Password:", "jane@host's password:", "Retype new password:", "Masukkan kata sandi:"]) {
    assert.equal(terminalPasswordPrompt(buffer([prompt])), prompt.trim());
  }
  assert.equal(terminalPasswordPrompt(buffer(["Enter passphrase for key '/home/jane/", ".ssh/test': "])), "Enter passphrase for key '/home/jane/.ssh/test':");
});

test("ignores command text, previous output, editor screens, and text beyond the cursor", () => {
  for (const prompt of ["$ echo Password:", "Invalid password:", "Password: entered", "Try again later"]) {
    assert.equal(terminalPasswordPrompt(buffer([prompt])), "");
  }
  assert.equal(terminalPasswordPrompt(buffer(["Password:"], "alternate")), "");
  assert.equal(terminalPasswordPrompt(buffer(["Password: still editing"], "normal", 9)), "");
});

test("closing or completing a session cannot dismiss another pending prompt", () => {
  const a = {session: 1}, b = {session: 2}, retry = {session: 1};
  passwordRequests.push(a,b);
  dismissPasswordRequest(a);
  passwordRequests.push(retry);
  dismissPasswordRequest(a);
  assert.deepEqual(passwordRequests.map(r => r.session), [2,1]);
  dismissPasswordRequest(retry);
  assert.equal(passwordRequests[0], b);
  dismissPasswordRequest(b);
});
