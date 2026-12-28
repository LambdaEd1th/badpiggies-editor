import assert from "node:assert/strict";
import test from "node:test";
import { createHost } from "../../app/web/host.js";

test("the player's log rolls over, clears and accepts new records", () => {
  let forwarded = 0;
  const player = { options: { onLog() { forwarded++; } } };
  const host = createHost(player);
  for (let i = 0; i <= 5000; i++) player.options.onLog("log", String(i));
  const { text, revision } = host.call("logs.read", null);
  const lines = text.split("\n");
  assert.equal(forwarded, 5001);
  assert.equal(lines.length, 5000);
  assert.equal(lines[0], "[INFO] 1");
  assert.equal(lines.at(-1), "[INFO] 5000");
  assert.equal(host.call("logs.read", revision), null);
  assert.equal(host.call("logs.clear").text, "");
  player.options.onLog("warn", "one\r\ntwo");
  assert.equal(host.call("logs.read", null).text, "[WARN] one\n[WARN] two");
});
