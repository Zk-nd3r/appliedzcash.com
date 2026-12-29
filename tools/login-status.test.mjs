// Tests of the status function of the Log in with Zcash demo, with a model of the WASM module.

import assert from "node:assert/strict";
import test from "node:test";
import { loginStatus } from "../scripts/login-status.js";

// The model has two of the rules of the check: the memo format and the amount.
const demo = {
  calls: [],
  login_request(memo, zatoshis) {
    this.calls.push([memo, zatoshis]);
    const fields = /^DO NOT MODIFY:\{zvs\/([0-9]{16}),([^,{}]+)\}$/.exec(memo);
    if (!fields) return { accepted: false, status: "refused: format", session: "", address: "" };
    if (BigInt(zatoshis) < 200000n) return { accepted: false, status: "refused: amount", session: "", address: "" };
    return { accepted: true, status: "accepted", session: fields[1], address: fields[2] };
  },
};
const SERVICE = "utest1service";
const text = (session) => ({ kind: "text", text: `DO NOT MODIFY:{zvs/${session},utest1user}` });
const note = (memo, amount = "200000", address = SERVICE) => ({ memo, amount, address, height: 70, first: true });

test("an accepted payment shows if its session ID is the session ID of the demo", () => {
  let session = "1234567890123456";
  const status = loginStatus(demo, SERVICE, () => session);
  assert.equal(status(note(text("1234567890123456"))), "accepted: the session ID of the demo");
  assert.equal(status(note(text("6543210987654321"))), "accepted: a different session ID");
  session = "6543210987654321";
  assert.equal(status(note(text("1234567890123456"))), "accepted: a different session ID");
});

test("a refused payment shows the reason of the check, and the check gets the memo text and the amount", () => {
  const status = loginStatus(demo, SERVICE, () => "1234567890123456");
  demo.calls = [];
  assert.equal(status(note({ kind: "text", text: "hello" })), "refused: format");
  assert.equal(status(note(text("1234567890123456"), "199999")), "refused: amount");
  assert.deepEqual(demo.calls, [["hello", "200000"], ["DO NOT MODIFY:{zvs/1234567890123456,utest1user}", "199999"]]);
});

test("a payment to a different address, and a memo that is not text, give an empty status", () => {
  const status = loginStatus(demo, SERVICE, () => "1234567890123456");
  demo.calls = [];
  assert.equal(status(note(text("1234567890123456"), "200000", "utest1user")), "");
  assert.equal(status(note({ kind: "binary", first_byte: 255 })), "");
  assert.deepEqual(demo.calls, []);
});
