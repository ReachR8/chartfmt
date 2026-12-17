const { runTests } = require('@vscode/test-electron');
const path = require('node:path');
const fs = require('node:fs');
const os = require('node:os');

async function run() {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'chartfmt-editor-'));
  fs.mkdirSync(path.join(root, 'templates'));
  fs.writeFileSync(path.join(root, 'Chart.yaml'), 'name: example\nversion: 1.0.0\n');
  fs.writeFileSync(path.join(root, 'templates', 'example.yaml'), 'kind:    ConfigMap\n');
  await runTests({
    extensionDevelopmentPath: path.resolve(__dirname, '..'),
    extensionTestsPath: path.resolve(__dirname, 'test.js'),
    launchArgs: [root, '--disable-extensions', '--disable-workspace-trust', '--no-sandbox'],
  });
}
run().catch(e => { console.error(e); process.exitCode = 1; });
