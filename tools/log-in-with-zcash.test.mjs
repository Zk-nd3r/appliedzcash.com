// A test of the page script scripts/log-in-with-zcash.js. The page and the server are fakes, and the WASM module is a model.
// The scan and the status function are the real ones. Run: node --test "tools/*.test.mjs"
import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import test from "node:test";
import { fields, frame } from "../scripts/testnet.js";
import { TIP_EVENT } from "../scripts/testnet-scan.js";

const SERVICE = "utest1service";
const PAID = "1234567890123456"; // the session ID of the login payments in blocks 70 and 71
const MEMO = `DO NOT MODIFY:{zvs/${PAID},utest1user}`;
const TXID = "46".padEnd(64, "0");
// Waits until the condition is true, for approximately 2 seconds or more. If the condition stays false, an assertion of the test fails.
const until = async (condition) => {
  for (let i = 0; i < 400 && !condition(); i += 1) await new Promise((resolve) => setTimeout(resolve, 5));
};

// A model of the WASM module. Blocks 70 and 71 each have one login payment to the service address.
globalThis.loginDemo = {
  customer_addresses: () => ({ addresses: [SERVICE, "utest1user"] }),
  login_uivk: () => "uivktest1login",
  payment_link: (address, amount, memo) => ({ uri: `zcash:${address}?amount=${amount}`, qr_svg: "<svg></svg>", memo }),
  login_request(memo) {
    const found = /^DO NOT MODIFY:\{zvs\/([0-9]{16}),([^,{}]+)\}$/.exec(memo);
    return found ? { accepted: true, status: "accepted", session: found[1] } : { accepted: false, status: "refused: format" };
  },
  scan_block([height]) {
    const paid = height === 70 || height === 71;
    const list = (value) => (paid ? [value] : []);
    return { height, txids: list(TXID), pools: list("Orchard"), indexes: list(0), amounts: list("200000"), addresses: list(SERVICE) };
  },
  tx_id: () => TXID,
  decrypt_tx: () => ({ pools: ["Orchard"], indexes: [0], amounts: ["200000"], addresses: [SERVICE], memos: [{ kind: "text", text: MEMO, first_byte: 0 }] }),
};
// The page script loads the WASM glue module from wasm/demo.js, which CI makes. Here, that module is the model.
const glue = "data:text/javascript,export default async () => {}; export const { customer_addresses, login_uivk, payment_link, login_request, scan_block, tx_id, decrypt_tx } = globalThis.loginDemo;";
registerHooks({
  resolve: (specifier, context, next) => (specifier.endsWith("/wasm/demo.js") ? { url: glue, shortCircuit: true } : next(specifier, context)),
});

// A fake server: one block for each height of GetBlockRange, and one transaction for GetTransaction.
const trailer = () => Object.assign(frame(new TextEncoder().encode("grpc-status: 0\r\n")), { 0: 0x80 });
globalThis.fetch = async (url, { body }) => {
  const msg = fields(body.subarray(5));
  const chunks = [];
  if (url.endsWith("/GetTransaction")) chunks.push(frame(Uint8Array.of(0x0a, 1, 70, 0x10, 70)));
  else for (let h = Number(fields(msg[1])[1]); h <= Number(fields(msg[2])[1]); h += 1) chunks.push(frame(Uint8Array.of(h)));
  chunks.push(trailer());
  let i = 0;
  const read = async () => (i < chunks.length ? { value: chunks[i++], done: false } : { done: true });
  return { ok: true, status: 200, headers: new Headers(), body: { getReader: () => ({ read, cancel: async () => {} }) } };
};

// A fake page: each element keeps its children, its text and its listeners.
globalThis.Node = class {
  kids = [];
  on = {};
  dataset = {};
  style = { setProperty() {} };
  value = "";
  textContent = "";
  append(...kids) { this.kids.push(...kids); }
  replaceChildren(...kids) { this.kids = kids; }
  setAttribute() {}
  addEventListener(type, fn) { this.on[type] = fn; }
};
const els = {};
const page = { hidden: false, on: {}, createElement: () => new Node(), getElementById: (id) => (els[id] ??= new Node()), addEventListener: (type, fn) => (page.on[type] = fn) };
globalThis.document = page;

const rows = () => els["scan-payments"].kids;
const memos = () => rows().map((row) => row.kids[6]?.textContent);
// The status of the listed payments. If the rows have different statuses, the text shows each status.
const statusCell = () => [...new Set(rows().map((row) => row.kids[5].textContent))].join(" / ");

test("the page script calculates the status of each listed payment again after a change of the session ID", async () => {
  await import("../scripts/log-in-with-zcash.js");
  const ready = () => els["demo-status"].textContent === "Ready";
  await until(ready);
  assert.ok(ready());
  page.on[TIP_EVENT]({ detail: { height: 100 } });
  await until(() => memos().length === 2 && memos().every((memo) => memo === MEMO));
  assert.deepEqual(memos(), [MEMO, MEMO]);
  const session = els["session-input"];
  assert.notEqual(session.value, PAID);
  assert.equal(statusCell(), "accepted: a different session ID");
  session.value = PAID;
  session.on.input();
  assert.equal(statusCell(), "accepted: the session ID of the demo");
  // The page script also calculates the status again for an ID that it refuses. The status function reads the field.
  session.value = "12";
  session.on.input();
  assert.equal(statusCell(), "accepted: a different session ID");
  assert.match(els["demo-status"].textContent, /16 decimal digits/);
  session.value = PAID;
  session.on.input();
  assert.equal(statusCell(), "accepted: the session ID of the demo");
  session.value = "";
  session.on.input();
  assert.equal(statusCell(), "accepted: a different session ID");
  // The button makes a new session ID. Thus, the status of the payments for the old ID changes.
  session.value = PAID;
  session.on.input();
  assert.equal(statusCell(), "accepted: the session ID of the demo");
  els["session-button"].on.click();
  await until(ready);
  assert.equal(statusCell(), "accepted: a different session ID");
  assert.ok(ready());
});
