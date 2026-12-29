// Authoring only. The game loads the PNGs, never this script or its dependency.
'use strict';
const fs = require('node:fs/promises');
const path = require('node:path');
const assert = require('node:assert/strict');
const sharp = require('sharp');

const out = path.resolve(__dirname, '../../../assets/museum/illustrations');
const keys = [
  'fossil', 'dinosaur', 'giant_creature', 'treasure',
  'wreck', 'research_station', 'alien_technology',
];
// Authored detail layers, independent of how many sites a new world rolls.
const details = [
  'fossil_1', 'fossil_2', 'fossil_3', 'dinosaur_1',
  'treasure_1', 'treasure_2', 'treasure_3', 'wreck_1', 'research_station_1',
];
const check = process.argv.includes('--check');
const selected = process.argv.slice(2).filter(arg => arg !== '--check');
const render = svg => sharp(Buffer.from(svg), {density: 288}).resize(512, 512);

async function exportPlate(key, ink) {
  const family = key.replace(/_\d+$/, '');
  const svg = await fs.readFile(path.join(__dirname, family + '.svg'), 'utf8');
  if (family !== key) {
    // Layer both sides of the actual master without copying the family drawing.
    // The marker is deliberately independent of any hard-coded canvas position.
    const detail = await fs.readFile(path.join(__dirname, 'details', key + '.svg'), 'utf8');
    const parts = detail.split('<!-- plate -->');
    assert.equal(parts.length, 2, key + ' needs exactly one plate marker');
    await savePlate(key, render(parts[0] + svg + parts[1]));
    return;
  }
  // Keep the object and its contact points, omit the site notes and loose foliage.
  const source = svg.replace(/<!-- field -->[\s\S]*?<!-- \/field -->/g, '');
  assert(source !== svg && !source.includes('<!-- field -->') && !source.includes('<!-- /field -->'));
  assert(source.includes('id="specimen"'));
  // The cut path can follow a spiral or mark openings, like the original masks.
  const keyline = source.match(/<path id="cut"[^>]+\/>/);
  const object = render(source);
  if (keyline) {
    const cut = await render(
      '<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512">' + keyline[0] + '</svg>'
    ).png().toBuffer();
    object.composite([{input: cut, blend: 'dest-out'}]);
  }
  const drawing = await object.png().toBuffer();
  const background = {r: 0, g: 0, b: 0, alpha: 0};
  const alpha = await sharp(drawing).trim({threshold: 0})
    .resize(448, 448, {fit: 'contain', background})
    .extend({top: 32, left: 32, right: 32, bottom: 32, background})
    .png().toBuffer();
  await savePlate(key, render(svg));
  await savePlate(key + '_unknown', render(ink).composite([{input: alpha, blend: 'dest-in'}]));
}

async function savePlate(key, pipeline) {
  const file = path.join(out, key + '.png');
  const data = await pipeline.png({compressionLevel: 9, adaptiveFiltering: true}).toBuffer();
  const {info, data: pixels} = await sharp(data).raw().toBuffer({resolveWithObject: true});
  assert.deepEqual([info.width, info.height, info.channels], [512, 512, 4]);
  let x0 = 512, x1 = -1, y0 = 512, y1 = -1, solid = 0;
  for (let i = 3; i < pixels.length; i += 4) {
    if (pixels[i] === 0) continue;
    const pixel = (i - 3) / info.channels;
    const x = pixel % info.width, y = Math.floor(pixel / info.width);
    x0 = Math.min(x, x0); x1 = Math.max(x, x1);
    y0 = Math.min(y, y0); y1 = Math.max(y, y1);
    if (pixels[i] >= 128) solid++;
  }
  const minMargin = key.endsWith('_unknown') ? 32 : 12;
  assert(Math.min(x0, y0, 511 - x1, 511 - y1) >= minMargin, file);
  assert(solid > 16000, file);
  if (check) assert(data.equals(await fs.readFile(file)), 'Different raster: ' + file);
  else await fs.writeFile(file, data);
  console.log(path.basename(file), [x0, y0, x1, y1].join(','), solid, data.length);
}

async function main() {
  const ink = await fs.readFile(path.join(__dirname, 'impression.svg'), 'utf8');
  if (!check) await fs.mkdir(out, {recursive: true});
  const all = [...keys, ...details];
  for (const key of selected) assert(all.includes(key), 'Unknown specimen: ' + key);
  for (const key of all) {
    const family = key.replace(/_\d+$/, '');
    if (!selected.length || selected.includes(key) || selected.includes(family)) {
      await exportPlate(key, ink);
    }
  }
}
main().catch(e => { console.error(e); process.exitCode = 1; });
