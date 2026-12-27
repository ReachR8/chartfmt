import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { format } from "prettier";
import * as plugin from "./index.js";

const render = (text, options = {}) =>
  format(text, {
    plugins: [plugin],
    parser: "chartfmt",
    endOfLine: "auto",
    ...options,
  });

test("formats an unsaved buffer twice with CRLF", async () => {
  const output = await render(
    "metadata:\r\n      name:    {{ .Values.app | quote }}\r\n",
  );
  assert.equal(output, "metadata:\r\n  name: {{ .Values.app | quote }}\r\n");
  assert.equal(await render(output), output);
});

test("preserves skipped templates and missing final newline", async () => {
  const source = "name:    {{ .Values.unclosed";
  assert.equal(await render(source), source);
  assert.equal(await render("key:   value"), "key: value");
});

test("uses the buffer directory for configuration and propagates errors", async (t) => {
  const dir = mkdtempSync(join(tmpdir(), "chartfmt plugin "));
  t.after(() => rmSync(dir, { recursive: true }));
  const config = join(dir, ".chartfmt.toml");
  const options = { filepath: join(dir, "example.yaml") };
  writeFileSync(config, "indent_size = 4");
  assert.equal(await render("a:\n      b:   c\n", options), "a:\n    b: c\n");
  writeFileSync(config, "indent_size = 0");
  await assert.rejects(render("a: b\n", options), { status: 2 });
});

test("honors exclude patterns through stdin filepath", async (t) => {
  const dir = mkdtempSync(join(tmpdir(), "chartfmt plugin "));
  t.after(() => rmSync(dir, { recursive: true }));
  writeFileSync(join(dir, ".chartfmt.toml"), 'exclude = ["skip.yaml"]\n');
  const source = "kind:    Pod\n";
  writeFileSync(join(dir, "skip.yaml"), source);
  assert.equal(await render(source, { filepath: join(dir, "skip.yaml") }), source);
});

test("ordinary YAML still uses Prettier", async () => {
  assert.equal(
    await format("a: [1,2]", { plugins: [plugin], filepath: "values.yaml" }),
    "a: [1, 2]\n",
  );
});
