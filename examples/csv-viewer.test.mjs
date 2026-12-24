import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import test from "node:test";
import { rows } from "./csv-viewer/rows.js";

test("handles quoted separators, escaped quotes, newlines and empty cells", () => {
  assert.deepEqual(rows('\uFEFFa,b,\r\n"c,d","a""b","e\nf"\r\n', ","),
    [["a", "b", ""], ["c,d", 'a"b', "e\nf"]]);
  assert.deepEqual(rows("a\tb\n", "\t"), [["a", "b"]]);
  assert.deepEqual(rows("", ","), []);
  assert.throws(() => rows('"oops', ","), /Unclosed/);
});

const base = new URL("../overlay/crates/zed/src/mods/", import.meta.url);
const modules = {
  "@jeg/main": new URL("./csv-viewer/main.js", import.meta.url),
  "@jeg/host": "api/host.js", "@jeg/state": "state/bridge.js",
  "@jeg/queue": "keymap/queue.js", "@jeg/scope": "runtime/scope.js",
  "@jeg/elements": "elements/builders.js", "@jeg/controls": "controls/controls.js",
  "gpui-kit": "api/gpui-kit.js", jeg: "api/jeg.js",
};
registerHooks({
  resolve(name, context, next) {
    if (!Object.hasOwn(modules, name)) return next(name, context);
    return { url: new URL(modules[name], base).href, shortCircuit: true };
  },
});

test("the shipped view driver renders a TSV snapshot", async () => {
  const driver = await import(new URL("api/driver.js", base));
  driver.init("{}", JSON.stringify({
    openedFile: { extension: "TSV", text: "City\tCount\nEdmonton\t12" },
  }), false);
  await Promise.resolve();
  const tree = driver.render("{}");
  assert.match(tree, /"Edmonton"/);
  assert.match(tree, /"12"/);
  assert.match(tree, /Rows 1–2 of 2/);
});
