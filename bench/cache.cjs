// Run after the extended benchmark has populated target/bench.
const { spawnSync } = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');
const assert = require('node:assert/strict');
const charts = require('./charts.json').map(({id, path: dir}) => path.join('target/bench', id, dir));
for (const [id, names] of Object.entries(require('./extended.json'))) {
  for (const name of names) charts.push(path.join('target/bench', id, 'charts', name));
}
for (const chart of charts) fs.accessSync(path.join(chart, 'Chart.yaml'));
const binary = 'target/release/chartfmt' + (process.platform === 'win32' ? '.exe' : '');
const times = {cold: [], warm: []};
for (let trial = 0; trial < 3; trial++) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'chartfmt-cache-'));
  try {
    let first;
    for (const phase of ['cold', 'warm']) {
      const start = performance.now();
      const result = spawnSync(binary, ['--cache', '--json', '--check', ...charts], {
        env: {...process.env, CHARTFMT_CACHE_DIR: dir}, encoding: 'utf8', maxBuffer: 32 << 20
      });
      times[phase].push(Math.round(performance.now() - start));
      if (result.error) throw result.error;
      assert.ok([0, 1, 2].includes(result.status), result.stderr);
      const report = JSON.parse(result.stdout);
      assert.equal(report.exit_code, result.status);
      assert.ok(report.files.length >= charts.length && !report.files.some(f => f.status === 'failed'));
      if (phase === 'cold') first = report;
      else assert.deepEqual(report, first);
    }
  } finally {
    fs.rmSync(dir, {recursive: true, force: true});
  }
}
for (const [phase, samples] of Object.entries(times)) {
  console.log(phase, 'median ms', samples.sort((a,b) => a-b)[1], samples);
}
