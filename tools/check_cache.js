const fs = require('fs');
const p = 'C:\\Users\\10784\\AppData\\Roaming\\com.akaogong.desktop\\vault-cache\\akaogong-official-2026.11.20.1749-2977593896-i5.json';
const j = JSON.parse(fs.readFileSync(p, 'utf8'));
console.log('keys:', Object.keys(j).join(','));
for (const k of Object.keys(j)) {
  const v = j[k];
  if (Array.isArray(v)) console.log(k, 'array', v.length);
  else if (v && typeof v === 'object') console.log(k, 'object keys', Object.keys(v).length);
  else console.log(k, JSON.stringify(v).slice(0, 120));
}
if (Array.isArray(j.papers)) {
  console.log('papers sample:', JSON.stringify(j.papers.slice(0, 2)));
  console.log('行测 papers:', j.papers.filter(x => (x.paperType || x.paper_type || '').includes('行测')).length);
  console.log('2026:', j.papers.filter(x => (x.title || '').includes('2026')).length);
}
