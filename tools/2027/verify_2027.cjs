// 2027 国考入库校验：字段/答案/id 唯一/材料与图片引用/试卷一致性
const fs = require('node:fs');
const path = require('node:path');
const Vault = 'E:\\考公全库_v3.46_明文';
const qRoot = path.join(Vault, '02-地区', '全国', '2027');
const mRoot = path.join(Vault, '04-材料', '全国', '2027');
const pRoot = path.join(Vault, '05-试卷', '全国', '2027');

const walk = (d, out = []) => {
  for (const e of fs.readdirSync(d, { withFileTypes: true })) {
    const p = path.join(d, e.name);
    if (e.isDirectory()) walk(p, out);
    else if (e.name.endsWith('.md')) out.push(p);
  }
  return out;
};
let err = 0;
const bad = (m) => { console.log('!! ' + m); err++; };

const qFiles = walk(qRoot);
const ids = new Set();
const qById = new Map();
const matsOnDisk = new Set(walk(mRoot).map(f => path.basename(f, '.md')));
let refImg = 0, refMat = 0;

for (const f of qFiles) {
  const t = fs.readFileSync(f, 'utf8');
  const g = (k) => { const m = t.match(new RegExp(`^${k}: (.*)$`, 'm')); return m ? m[1].trim() : ''; };
  const id = g('question_id');
  if (!id) { bad(`${f} 缺 question_id`); continue; }
  if (path.basename(f, '.md') !== id) bad(`${id} 文件名不一致`);
  if (ids.has(id)) bad(`${id} 重复`); ids.add(id);
  const ans = g('correct_answer');
  if (!/^[A-E]{1,2}$/.test(ans)) bad(`${id} 答案异常: "${ans}"`);
  for (const k of ['paper_id', 'subject', 'subtype', 'batch', 'knowledge_points']) {
    if (!t.includes(k + ':')) bad(`${id} 缺字段 ${k}`);
  }
  const mid = g('material_id');
  if (mid && mid !== 'null' && !matsOnDisk.has(mid)) bad(`${id} 材料缺失 ${mid}`);
  if (!/故正确答案为/.test(t)) bad(`${id} 解析缺结论`);
  if (/https?:\/\//.test(t.replace(/^\s*source.*$/gm, ''))) {
    const left = t.match(/!\[[^\]]*\]\(https?:\/\/[^)]+\)/);
    if (left) bad(`${id} 仍有外链图 ${left[0].slice(0, 80)}`);
  }
  for (const m of t.matchAll(/!\[\[([^\]]+)\]\]/g)) {
    const ref = m[1].split('|')[0].trim();
    if (ref.startsWith('09-附件/')) {
      refImg++;
      if (!fs.existsSync(path.join(Vault, ref))) bad(`${id} 图片不存在 ${ref}`);
    } else if (ref.startsWith('MAT-')) {
      refMat++;
      if (!matsOnDisk.has(ref)) bad(`${id} 材料引用不存在 ${ref}`);
    } else bad(`${id} 未知引用 ${ref}`);
  }
  qById.set(id, g('paper_id'));
}

for (const pf of walk(pRoot)) {
  const t = fs.readFileSync(pf, 'utf8');
  const pid = t.match(/^paper_id: (.*)$/m)[1].trim();
  const qids = [...t.matchAll(/^- (CN-2027-\S+)$/gm)].map(m => m[1]);
  const declared = Number(t.match(/^question_count: (\d+)$/m)[1]);
  if (qids.length !== declared) bad(`${pid} question_count=${declared} 实际=${qids.length}`);
  for (const q of qids) {
    if (!qById.has(q)) bad(`${pid} 题目不存在 ${q}`);
    else if (qById.get(q) !== pid) bad(`${pid} 题目 ${q} paper_id=${qById.get(q)}`);
  }
  for (const m of t.matchAll(/^- (MAT-CN-2027-\S+)$/gm)) {
    if (!matsOnDisk.has(m[1])) bad(`${pid} 材料不存在 ${m[1]}`);
  }
  console.log(`${pid}: ${declared} 题校验完成`);
}
console.log(`\n题目 ${qFiles.length}，材料 ${matsOnDisk.size}，图片引用 ${refImg} 处，材料引用 ${refMat} 处`);
console.log(err === 0 ? '校验全部通过' : `共 ${err} 处问题`);
