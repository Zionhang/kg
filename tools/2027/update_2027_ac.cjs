// A: 选项改 `- A. 文本`（客户端 parse_options 只认此格式）
// C: knowledge_points 复用 2026 kp_mapping.tsv 升级到库内知识点路径
// 完成后用 parse_options 同款规则全量校验
const fs = require('node:fs');
const path = require('node:path');
const Vault = 'E:\\考公全库_v3.46_明文';
const qRoot = path.join(Vault, '02-地区', '全国', '2027');
const all = JSON.parse(fs.readFileSync('d:\\TK\\trae\\kg\\tools\\2027\\records.json', 'utf8'));
const CODE = { 政治理论: 'ZZLL', 常识判断: 'CS', 言语理解与表达: 'YY', 数量关系: 'SL', 判断推理: 'PD', 资料分析: 'ZL' };
const pad4 = (n) => String(n).padStart(4, '0');

// 2026 映射表：考点 -> 知识点路径（第5列，跳过 —）
const kpMap = new Map();
for (const line of fs.readFileSync('d:\\TK\\trae\\kg\\tools\\2026\\kp_mapping.tsv', 'utf8').split(/\r?\n/).slice(1)) {
  const p = line.split('\t');
  if (p.length >= 5 && p[4] && p[4] !== '—' && p[0] !== '(空)') kpMap.set(p[0].trim(), p[4].trim());
}
console.log(`2026 映射表考点数: ${kpMap.size}`);
// 2027 新增考点补充（均指向 2026 已验证的库内路径）
const extra = {
  '数量规律-线': '判断推理/深度原子知识/图形数量规律',
  '特殊规律-功能元素': '判断推理/深度原子知识/图形属性规律',
  '哲学-其他': '政治理论/政治理论',
  '刑法': '常识判断/深度原子知识/法条主体条件后果',
};
for (const [k, v] of Object.entries(extra)) if (!kpMap.has(k)) kpMap.set(k, v);

// qid -> 记录
const byId = new Map();
for (const { paper, recs } of all) {
  for (const r of recs) byId.set(`CN-2027-XC${paper.bc}-${CODE[r.mod]}-${pad4(r.no)}`, r);
}

const walk = (d, out = []) => {
  for (const e of fs.readdirSync(d, { withFileTypes: true })) {
    const p = path.join(d, e.name);
    if (e.isDirectory()) walk(p, out);
    else if (e.name.endsWith('.md')) out.push(p);
  }
  return out;
};

let fixedOpt = 0, kpUpgraded = 0, kpFallback = 0;
const missKp = new Map();
const files = walk(qRoot);
for (const f of files) {
  const qid = path.basename(f, '.md');
  const rec = byId.get(qid);
  let t = fs.readFileSync(f, 'utf8');

  // A: 重写选项区
  const s = t.indexOf('## 选项'), e = t.indexOf('## 正确答案');
  if (s < 0 || e < 0) { console.log(`!! ${qid} 选项区异常`); continue; }
  const seg = t.slice(s, e);
  const opts = [];
  let cur = null;
  for (const line of seg.split('\n').slice(1)) {
    const m = line.trim().match(/^- ([A-F])$/);
    const m2 = line.trim().match(/^- ([A-F])[.．、]\s*(.+)$/);
    if (m) { if (cur) opts.push(cur); cur = { L: m[1], T: [] }; }
    else if (m2) { if (cur) { opts.push(cur); cur = null; } opts.push({ L: m2[1], T: [m2[2]] }); }
    else if (cur && line.trim()) cur.T.push(line.trim());
  }
  if (cur) opts.push(cur);
  const newSeg = '## 选项\n\n' + opts.map(o => `- ${o.L}. ${o.T.join(' ')}`).join('\n') + '\n\n';
  if (newSeg !== seg) { t = t.slice(0, s) + newSeg + t.slice(e); fixedOpt++; }

  // C: 知识点映射
  if (rec) {
    const paths = [];
    for (const k of rec.kp) {
      const hit = kpMap.get(k);
      if (hit) { if (!paths.includes(hit)) paths.push(hit); }
      else missKp.set(k, (missKp.get(k) || 0) + 1);
    }
    if (paths.length) {
      const sub = rec.mod + '/' + (rec.subtype || rec.mod);
      const oldKp = `knowledge_points:\n- ${sub}`;
      const newKp = 'knowledge_points:\n' + paths.map(p => '- ' + p).join('\n');
      if (t.includes(oldKp)) { t = t.replace(oldKp, newKp); kpUpgraded++; }
      else {
        t = t.replace(/^knowledge_points:\n(?:- .+\n)+/m, newKp + '\n');
        kpUpgraded++;
      }
    } else kpFallback++;
  }
  fs.writeFileSync(f, t, 'utf8');
}
console.log(`选项格式修正 ${fixedOpt}/${files.length}；知识点映射升级 ${kpUpgraded}，兜底 ${kpFallback}`);
console.log('未命中考点 TOP20:');
[...missKp.entries()].sort((a, b) => b[1] - a[1]).slice(0, 20).forEach(([k, v]) => console.log(`  ${k}: ${v}`));

// 校验：客户端 parse_options 同款规则
let bad = 0, totalOpt = 0;
for (const f of files) {
  const t = fs.readFileSync(f, 'utf8');
  const seg = t.slice(t.indexOf('## 选项'), t.indexOf('## 正确答案'));
  const out = [];
  for (const line of seg.split('\n')) {
    let x = line.trim();
    if (x.startsWith('- ')) x = x.slice(2);
    const m = x.match(/^([A-Z])[.、．)）。:]\s*(.*)$/);
    if (m && m[2].trim()) out.push({ key: m[1], text: m[2].trim() });
  }
  totalOpt += out.length;
  if (out.length < 4) { console.log(`!! ${path.basename(f)} 解析出选项=${out.length}`); bad++; }
}
console.log(bad === 0 ? `选项校验通过：${files.length} 题共 ${totalOpt} 个选项，全部 ≥4 且文字非空` : `选项校验 ${bad} 处异常`);
