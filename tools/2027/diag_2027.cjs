// 材料归属 + 图片统计诊断
const fs = require('node:fs');
const all = JSON.parse(fs.readFileSync('d:\\TK\\trae\\kg\\tools\\2027\\records.json', 'utf8'));
let urls = new Set();
const imgRe = /!\[[^\]]*\]\((https?:\/\/[^)\s]+)\)/g;
for (const { paper, recs, mats } of all) {
  console.log(`=== ${paper.batch} ===`);
  for (const m of mats) {
    const users = recs.filter(r => r.mat === m.idx).map(r => r.no);
    const mod = recs.find(r => r.mat === m.idx);
    console.log(`材料#${m.idx} [${mod ? mod.mod : '?'}] 题=${users.join(',') || '无!'} 正文${m.body.length}字 图=${(m.body.match(imgRe) || []).length}`);
  }
  for (const r of recs) {
    for (const t of [r.stem, r.expl, ...r.opts]) {
      for (const m of t.matchAll(imgRe)) urls.add(m[1]);
    }
  }
  for (const m of mats) for (const x of m.body.matchAll(imgRe)) urls.add(x[1]);
  const noAns = recs.filter(r => !/故正确答案为/.test(r.expl));
  console.log(`解析无"故正确答案为"的题: ${noAns.length ? noAns.map(r => r.no).join(',') : '无'}`);
  const sample = recs.find(r => r.mat);
  if (sample) console.log(`材料题样例 第${sample.no}题 题干前80字: ${sample.stem.slice(0, 80)}`);
}
console.log(`\n外链图片去重总数: ${urls.size}`);
let formula = 0; for (const u of urls) if (u.includes('formulas')) formula++;
console.log(`其中公式图: ${formula}，普通图: ${urls.size - formula}`);
fs.writeFileSync('d:\\TK\\trae\\kg\\tools\\2027\\image_urls.json', JSON.stringify([...urls], null, 1), 'utf8');
