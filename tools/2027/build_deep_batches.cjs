// B1: 跨卷共享分组（key 含选项原文与图片URL，防图形题套话误并），答案一致性校验，切批
const fs = require('node:fs');
const path = require('node:path');
const all = JSON.parse(fs.readFileSync('d:\\TK\\trae\\kg\\tools\\2027\\records.json', 'utf8'));
const OUT = 'd:\\TK\\trae\\kg\\tools\\2027';
const CODE = { 政治理论: 'ZZLL', 常识判断: 'CS', 言语理解与表达: 'YY', 数量关系: 'SL', 判断推理: 'PD', 资料分析: 'ZL' };
const pad4 = (n) => String(n).padStart(4, '0');
const norm = (s) => s.replace(/!\[[^\]]*\]\([^)]*\)/g, m => m).replace(/[\s，。、；：""''（）()【】？?．.]/g, '');

const groups = new Map();
for (const { paper, recs } of all) {
  for (const r of recs) {
    const qid = `CN-2027-XC${paper.bc}-${CODE[r.mod]}-${pad4(r.no)}`;
    const key = norm(r.stem).slice(0, 100) + '|' + r.opts.join('');
    if (!groups.has(key)) groups.set(key, []);
    groups.get(key).push({ qid, bc: paper.bc, batch: paper.batch, r });
  }
}

let ansSplit = 0;
const list = [];
for (const arr of groups.values()) {
  // 答案一致性：不一致按答案再拆组（各组独立生成）
  const byAns = new Map();
  for (const m of arr) {
    if (!byAns.has(m.r.ans)) byAns.set(m.r.ans, []);
    byAns.get(m.r.ans).push(m);
  }
  if (byAns.size > 1) { ansSplit++; console.log(`答案不一致组: ${arr.map(m => m.qid + '=' + m.r.ans).join(' ')}`); }
  for (const sub of byAns.values()) list.push(sub);
}

// 代表 = 解析最长；按模块排序，同模块连续
list.sort((a, b) => {
  const order = { 政治理论: 0, 常识判断: 1, 言语理解与表达: 2, 数量关系: 3, 判断推理: 4, 资料分析: 5 };
  return order[a[0].r.mod] - order[b[0].r.mod] || a[0].r.no - b[0].r.no;
});
const outGroups = list.map((arr, i) => {
  const rep = [...arr].sort((x, y) => y.r.expl.length - x.r.expl.length)[0];
  return {
    gid: 'G' + String(i + 1).padStart(4, '0'),
    mod: rep.r.mod, subtype: rep.r.subtype, kp: rep.r.kp,
    members: arr.map(m => m.qid),
    rep: { qid: rep.qid, batch: rep.batch, no: rep.r.no, stem: rep.r.stem, opts: rep.r.opts, ans: rep.r.ans, expl: rep.r.expl },
  };
});
fs.writeFileSync(path.join(OUT, 'deep_groups.json'), JSON.stringify(outGroups, null, 1), 'utf8');
console.log(`总题 395 → 共享组 ${outGroups.length}（答案不一致拆组 ${ansSplit} 次）`);
const byMod = {};
for (const g of outGroups) byMod[g.mod] = (byMod[g.mod] || 0) + 1;
console.log('各模块需生成组数:', JSON.stringify(byMod));

// 切批：20 组/批，紧凑 JSON 便于整批读取
fs.mkdirSync(path.join(OUT, 'batches'), { recursive: true });
fs.mkdirSync(path.join(OUT, 'deep'), { recursive: true });
let b = 0;
for (let i = 0; i < outGroups.length; i += 20) {
  b++;
  const slice = outGroups.slice(i, i + 20);
  fs.writeFileSync(path.join(OUT, 'batches', `batch_${String(b).padStart(2, '0')}.json`), JSON.stringify(slice), 'utf8');
}
console.log(`切批完成: ${b} 批 × 20 组`);
