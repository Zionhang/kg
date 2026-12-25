const fs = require('fs');
const zlib = require('zlib');

const listPath = process.argv[2];
let raw = fs.readFileSync(listPath, 'utf8').replace(/^\uFEFF/, '');
const files = raw.split(/\r?\n/).map(s => s.trim()).filter(Boolean);

let ok = 0;
const fail = [];
for (const f of files) {
  try {
    const b = fs.readFileSync(f);
    const out = zlib.brotliDecompressSync(b);
    const isImg =
      (out.length > 8 && out[0] === 0x89 && out[1] === 0x50) ||
      (out.length > 2 && out[0] === 0xff && out[1] === 0xd8) ||
      (out.length > 12 && out.slice(0, 4).toString('ascii') === 'RIFF');
    if (isImg) {
      fs.writeFileSync(f, out);
      ok++;
    } else {
      fail.push(f + ' => ' + out.slice(0, 8).toString('hex'));
    }
  } catch (e) {
    fail.push(f + ' !! ' + e.message);
  }
}
console.log('fixed', ok, 'failed', fail.length);
fail.slice(0, 20).forEach(x => console.log(x));
