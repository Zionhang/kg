const fs = require('fs');
const path = require('path');
const zlib = require('zlib');
const dir = 'E:\\考公全库_v3.46_明文\\09-附件\\省考\\2026\\网络图';
const sig = Buffer.from([0x89, 0x50, 0x4e, 0x47]);
let fixed = 0, bad = 0;
for (const name of fs.readdirSync(dir)) {
  if (!name.endsWith('.png')) continue;
  const p = path.join(dir, name);
  const buf = fs.readFileSync(p);
  if (buf.length > 4 && buf.subarray(0, 4).equals(sig)) continue;
  try {
    const out = zlib.brotliDecompressSync(buf);
    if (out.length > 8 && out.subarray(0, 4).equals(sig)) {
      fs.writeFileSync(p, out);
      fixed++;
      continue;
    }
  } catch (e) {}
  bad++;
}
console.log('brotli修复=' + fixed + ' 仍异常=' + bad);
