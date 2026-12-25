import { execFileSync } from "node:child_process";
import { existsSync } from "node:fs";
import { delimiter, dirname, isAbsolute, join, resolve } from "node:path";

function binary() {
  const name = process.platform === "win32" ? "chartfmt.exe" : "chartfmt";
  for (const dir of (process.env.PATH ?? "").split(delimiter)) {
    if (isAbsolute(dir) && existsSync(join(dir, name))) return join(dir, name);
  }
  throw new Error("Install chartfmt on PATH and restart your editor.");
}

export const parsers = {
  chartfmt: {
    astFormat: "chartfmt-document",
    locStart: () => 0,
    locEnd: (node) => node.length,
    parse(text, { filepath }) {
      const args = ["-"];
      if (filepath) args.push("--stdin-filepath", resolve(filepath));
      const output = execFileSync(binary(), args, {
        cwd: filepath ? dirname(resolve(filepath)) : process.cwd(),
        input: text,
        encoding: "utf8",
        maxBuffer: Math.max(16 * 1024 * 1024, Buffer.byteLength(text) * 4),
        stdio: ["pipe", "pipe", "inherit"],
        windowsHide: true,
      });
      return { type: "Document", length: text.length, output };
    },
  },
};

export const printers = {
  "chartfmt-document": {
    print: (path) => path.node.output,
  },
};
