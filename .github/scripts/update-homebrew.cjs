// Run from the checkout used to build the verified release bundle.
const fs = require('node:fs');
const version = require('../../vscode/package.json').version;
const sums = new Map();
for (const line of fs.readFileSync(process.argv[2], 'utf8').trim().split(/\r?\n/)) {
  const match = /^([a-f0-9]{64})  (chartfmt-[\w.-]+)$/.exec(line);
  if (!match || sums.has(match[2])) throw Error('Invalid or duplicate checksum');
  sums.set(match[2], match[1]);
}
const path = 'Formula/chartfmt.rb';
const needed = new Set(['chartfmt-macos-arm64', 'chartfmt-macos-x86_64', 'chartfmt-linux-x86_64']);
const formula = fs.readFileSync(path, 'utf8')
  .replace(/^  version "[^"]+"/m, '  version "' + version + '"')
  .replace(/(\/(chartfmt-[\w-]+)", using: :nounzip\s+sha256 ")[a-f0-9]{64}"/g,
    (_, prefix, name) => {
      if (!needed.delete(name) || !sums.has(name)) throw Error('Unexpected or missing asset ' + name);
      return prefix + sums.get(name) + '"';
    });
if (needed.size || !formula.includes('  version "' + version + '"')) throw Error('Incomplete formula');
fs.writeFileSync(path, formula);
