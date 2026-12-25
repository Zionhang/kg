// 2027 三卷跨卷重复统计（只读分析）
const fs = require('node:fs');
const all = JSON.parse(fs.readFileSync('d:\\TK\\trae\\kg\\tools\\2027\\records.json', 'utf8'));
const norm = (s) => s.replace(/!\[[^\]]*\]\([^)]*\)/g, '').replace(/[\s，。、；：""''（）()【】？?．.]/g, '');
const key = (r) => { const s = norm(r.stem); return s.slice(0, 80); };

const papers = all.map(({ paper, recs }) => ({ bc: paper.bc, recs }));
const map = new Map(); // key -> [{bc,no}]
let innerDup = 0;
for (const { bc, recs } of papers) {
  const seen = new Set();
  for (const r of recs) {
    const k = key(r);
    if (seen.has(k)) { innerDup++; console.log(`卷内重复 ${bc} 第${r.no}题`); }
    seen.add(k);
    if (!map.has(k)) map.set(k, []);
    map.get(k).push({ bc, no: r.no });
  }
}
const total = papers.reduce((s, p) => s + p.recs.length, 0);
const shared = [...map.values()].filter(v => v.length > 1);
console.log(`总题数=${total}  唯一题干=${map.size}  跨卷重复组=${shared.length}  卷内重复=${innerDup}`);
const pair = { 'FS,DS': 0, 'FS,XZ': 0, 'DS,XZ': 0, 'FS,DS,XZ': 0 };
for (const v of shared) {
  const bcs = [...new Set(v.map(x => x.bc))].sort().join(',');
  pair[bcs] = (pair[bcs] || 0) + 1;
}
console.log('重复分布:', JSON.stringify(pair));
console.log('\n重复样例(前5组):');
for (const v of shared.slice(0, 5)) console.log('  ' + v.map(x => `${x.bc}#${x.no}`).join(' = '));
