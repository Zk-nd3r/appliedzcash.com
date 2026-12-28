// Tests of the status function of the Wallet-native orders demo, with a model of the WASM module.

import assert from "node:assert/strict";
import test from "node:test";
import { orderStatus } from "../scripts/order-status.js";

// The model has three of the rules of the operator: the value, the MAC (the key is "k") and the duplicate.
const demo = {
  calls: 0,
  order_status(memo, amount, key, participant, height, counted) {
    this.calls += 1;
    this.height = height;
    if (amount !== "1000") return { code: 4, status: "wrong value" };
    if (key !== "k") return { code: 7, status: "bad MAC" };
    return counted.split("\n").includes(memo.split(" ")[3].slice(2)) ? { code: 6, status: "duplicate" } : { code: 0, status: "counted" };
  },
};
const text = (nonce) => ({ kind: "text", text: `toypoll1 r=aa t=7 n=${nonce} x=100 c=yes mac=00` });
const list = (status, memos, amounts = []) =>
  memos.map((memo, at) => status({ memo, amount: amounts[at] ?? "1000", height: 70 + at, first: at === 0 }));

test("the second order with the same nonce is a duplicate, in each sequence", () => {
  const status = orderStatus(demo, () => ({ key: "k", participant: 7 }));
  const memos = [text("01"), text("02"), text("01")];
  assert.deepEqual(list(status, memos), ["0 counted", "0 counted", "6 duplicate"]);
  assert.deepEqual(list(status, memos), ["0 counted", "0 counted", "6 duplicate"]);
  assert.equal(demo.height, 72);
});

test("an order that is not counted does not make a later order a duplicate", () => {
  const input = { key: "k", participant: 7 };
  const status = orderStatus(demo, () => ({ ...input }));
  const memos = [text("01"), text("01"), text("01")];
  assert.deepEqual(list(status, memos, ["999"]), ["4 wrong value", "0 counted", "6 duplicate"]);
  input.key = "other";
  assert.deepEqual(list(status, memos), ["7 bad MAC", "7 bad MAC", "7 bad MAC"]);
});

test("a memo that is not text, and an empty participant field, give an empty status", () => {
  const input = { key: "k", participant: 7 };
  const status = orderStatus(demo, () => input);
  demo.calls = 0;
  assert.deepEqual(list(status, [{ kind: "binary", hex: "00" }, text("01")]), ["", "0 counted"]);
  assert.deepEqual(list(status, [{ kind: "binary", hex: "00" }, text("01")]), ["", "0 counted"]);
  input.participant = null;
  assert.deepEqual(list(status, [text("02")]), [""]);
  assert.equal(demo.calls, 2);
});
