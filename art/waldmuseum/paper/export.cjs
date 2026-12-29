// Authoring only. No font or third-party drawing is embedded in the SVGs.
'use strict';
const fs = require('node:fs/promises');
const path = require('node:path');
const assert = require('node:assert/strict');
const sharp = require('sharp');

async function exportPaper() {
  const out = path.resolve(__dirname, '../../../assets/museum/paper');
  const check = process.argv.includes('--check');
  if (!check) await fs.mkdir(out, {recursive: true});
  for (const name of ['book', 'slot', 'selection', 'seal', 'label', 'lens', 'pen', 'stand']) {
    const src = path.join(__dirname, name + '.svg');
    const file = path.join(out, name + '.png');
    const png = await sharp(src, {density: 144}).png({compressionLevel: 9}).toBuffer();
    if (check) assert(png.equals(await fs.readFile(file)), 'Stale raster: ' + name);
    else await fs.writeFile(file, png);
    console.log(name, png.length);
  }
}
exportPaper().catch(e => { console.error(e); process.exitCode = 1; });
