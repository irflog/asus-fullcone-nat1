#!/bin/sh
set -eu
ROOT=$(unset CDPATH; cd -- "$(dirname -- "$0")/.." && pwd)
node - "$ROOT/router-ui/asus-fullcone-nat1.asp" <<'JS'
const fs = require('fs');
const file = process.argv[2];
const html = fs.readFileSync(file, 'utf8');
const m = html.match(/<script type="text\/javascript">\n([\s\S]*?)<\/script>/);
if (!m) {
  console.error('inline script not found in ' + file);
  process.exit(1);
}
let js = m[1]
  .replace(/<% get_custom_settings\(\); %>/g, '{}')
  .replace(/<% nvram_get\("preferred_lang"\); %>/g, 'CN')
  .replace(/<%[\s\S]*?%>/g, '""');
const os = require('os');
const path = require('path');
const tmp = path.join(os.tmpdir(), 'asus-fullcone-nat1-page-' + process.pid + '.js');
fs.writeFileSync(tmp, js);
try {
  new Function(js);
  console.log('UI JS syntax OK');
} catch (e) {
  console.error('UI JS syntax error: ' + e.message);
  process.exitCode = 1;
} finally {
  try { fs.unlinkSync(tmp); } catch (_) {}
}
JS
