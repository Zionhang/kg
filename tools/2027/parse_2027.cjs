// 解析 2027 国考行测三卷（粉笔整卷导出 md）为结构化记录
// 用法: node parse_2027.cjs [diag]
const fs = require('node:fs');
const path = require('node:path');

const SRC = 'E:\\有望\\123\\123\\2027年国考行测卷子';
const OUT = 'd:\\TK\\trae\\kg\\tools\\2027';
const DIAG = process.argv.includes('diag');

const papers = [
  { file: '2027年国家公务员录用考试《行测》题（副省级网友回忆版）.md', batch: '副省级', bc: 'FS' },
  { file: '2027年国家公务员录用考试《行测》题（地市级网友回忆版）.md', batch: '地市级', bc: 'DS' },
  { file: '2027年国家公务员录用考试《行测》题（行政执法卷网友回忆版）.md', batch: '行政执法卷', bc: 'XZ' },
];
const MODS = ['政治理论', '常识判断', '言语理解与表达', '数量关系', '判断推理', '资料分析'];
const SUBS = ['图形推理', '定义判断', '类比推理', '逻辑判断', '数字推理', '数学运算',
  '选词填空', '片段阅读', '语句表达', '文章阅读', '逻辑填空'];
const CODE = { 政治理论: 'ZZLL', 常识判断: 'CS', 言语理解与表达: 'YY', 数量关系: 'SL', 判断推理: 'PD', 资料分析: 'ZL' };

const all = [];
let bad = 0;

for (const p of papers) {
  const text = fs.readFileSync(path.join(SRC, p.file), 'utf8');
  const lines = text.split(/\r?\n/);
  const recs = [], mats = [];
  let curMod = null, curSub = null, pendingMat = null;

  const nonEmpty = (i) => { while (i < lines.length && lines[i].trim() === '') i++; return i; };

  let i = 0;
  while (i < lines.length) {
    const line = lines[i].trim();

    // 模块标题：独立行 + 后面紧跟（N题）
    if (MODS.includes(line)) {
      const j = nonEmpty(i + 1);
      if (/^（\d+题）$/.test(lines[j] ? lines[j].trim() : '')) {
        curMod = line; curSub = null;
        if (DIAG) console.log(`[${p.bc}] 模块 ${line} @line${i}`);
        i = j + 1; continue;
      }
    }
    // 小节标题（判断推理等模块内）
    if (SUBS.includes(line)) {
      const j = nonEmpty(i + 1);
      const nxt = lines[j] ? lines[j].trim() : '';
      if (/^（\d+题）$/.test(nxt) || /^\d{1,3}\.$/.test(nxt) || MODS.includes(nxt) === false) {
        // 仅当不是题干内容时才算小节：小节标题前不应在题内（题内解析由题解析消耗）
        curSub = line;
        if (DIAG) console.log(`[${p.bc}]   小节 ${line} @line${i}`);
        i++; continue;
      }
    }
    // 材料块
    if (line === '材料') {
      let j = i + 1; const body = []; let group = [];
      while (j < lines.length) {
        const l = lines[j].trim();
        if (/^\d{1,3}\.$/.test(l)) break;
        const g = l.replace(/\s/g, '');
        if (/^(\d+题)+$/.test(g)) {
          group = (g.match(/\d+/g) || []).map(Number);
        } else if (l !== '' && !/^（\d+题）$/.test(l)) {
          body.push(lines[j]);
        }
        j++;
      }
      pendingMat = { idx: mats.length + 1, body: body.join('\n').trim(), group, beforeNo: group[0] || null };
      mats.push(pendingMat);
      if (DIAG) console.log(`[${p.bc}] 材料#${pendingMat.idx} 组=${group.join(',')} 正文${pendingMat.body.length}字`);
      i = j; continue;
    }
    // 题目
    const qm = line.match(/^(\d{1,3})\.$/);
    if (qm) {
      const no = Number(qm[1]);
      let j = nonEmpty(i + 1);
      const qtype = lines[j] ? lines[j].trim() : '';
      if (!/题$/.test(qtype)) { console.log(`[${p.bc}] !! 第${no}题 题型行异常: ${qtype}`); bad++; }
      j = nonEmpty(j + 1);
      // 题干到 - A
      const stem = [];
      while (j < lines.length && !/^- [A-F]$/.test(lines[j].trim())) { stem.push(lines[j]); j++; }
      // 选项
      const opts = [];
      while (j < lines.length) {
        const om = lines[j].trim().match(/^- ([A-F])$/);
        if (!om) break;
        j++;
        const body = [];
        while (j < lines.length) {
          const l = lines[j].trim();
          if (/^- [A-F]$/.test(l) || /^[A-F]{1,2}正确答案$/.test(l)) break;
          if (l !== '') body.push(l);
          j++;
        }
        opts.push(body.join('\n'));
      }
      // 答案
      let k = nonEmpty(j);
      const am = lines[k] ? lines[k].trim().match(/^([A-F]{1,2})正确答案$/) : null;
      const ans = am ? am[1] : '';
      if (!am) { console.log(`[${p.bc}] !! 第${no}题 答案行异常: ${lines[k]}`); bad++; }
      // 解析
      k = lines.findIndex((l, idx) => idx > k && l.trim() === '解析');
      if (k < 0) { console.log(`[${p.bc}] !! 第${no}题 缺解析标记`); bad++; break; }
      const expl = [];
      k++;
      while (k < lines.length && lines[k].trim() !== '题目讨论') { expl.push(lines[k]); k++; }
      // 考点
      let kp = [];
      const kk = lines.findIndex((l, idx) => idx > k && l.trim() === '考点');
      const ks = lines.findIndex((l, idx) => idx > k && l.trim() === '来源');
      if (kk > 0 && ks > kk) {
        for (let x = kk + 1; x < ks; x++) { const l = lines[x].trim(); if (l) kp.push(l); }
      }
      // 来源
      let srcLine = '';
      if (ks > 0) {
        const se = nonEmpty(ks + 1);
        srcLine = lines[se] ? lines[se].trim() : '';
        const sm = srcLine.match(/第(\d+)题$/);
        if (!sm) { console.log(`[${p.bc}] !! 第${no}题 来源行异常: ${srcLine}`); bad++; }
        // 跳到「笔记」
        let e = se;
        while (e < lines.length && lines[e].trim() !== '笔记') e++;
        i = e + 1;
      } else { console.log(`[${p.bc}] !! 第${no}题 缺来源`); bad++; i = k + 1; }

      // 材料归属
      let mat = null;
      for (const m of mats) { if (m.group.includes(no)) { mat = m.idx; break; } }
      const stemText = stem.join('\n').trim()
        .replace(/^\s*单选题\s*$/, '')
        .trim();
      recs.push({
        no, mod: curMod, subtype: curSub || curMod, qtype,
        stem: stemText, opts, ans,
        expl: expl.join('\n').trim(), kp, src: srcLine,
        mat, batch: p.batch, bc: p.bc,
      });
      if (opts.length < 4) { console.log(`[${p.bc}] !! 第${no}题 选项数=${opts.length}`); bad++; }
      continue;
    }
    i++;
  }

  const byMod = {};
  for (const r of recs) byMod[r.mod] = (byMod[r.mod] || 0) + 1;
  for (let x = 0; x < recs.length; x++) {
    if (recs[x].no !== x + 1) { console.log(`[${p.bc}] !! 题号不连续: 第${x + 1}条 no=${recs[x].no}`); bad++; }
    if (!recs[x].ans) { console.log(`[${p.bc}] !! 第${recs[x].no}题 无答案`); bad++; }
    if (!recs[x].stem) { console.log(`[${p.bc}] !! 第${recs[x].no}题 无题干`); bad++; }
  }
  console.log(`[${p.bc}] ${p.batch}: ${recs.length} 题, 材料 ${mats.length} 块`, JSON.stringify(byMod));
  const noMat = mats.filter(m => !recs.some(r => r.mat === m.idx));
  if (noMat.length) console.log(`[${p.bc}] ?? 未被引用的材料: ${noMat.map(m => m.idx).join(',')}`);
  all.push({ paper: p, recs, mats });
}

console.log(bad === 0 ? '解析诊断：全部通过' : `解析诊断：${bad} 处异常`);
if (!DIAG) {
  fs.mkdirSync(OUT, { recursive: true });
  fs.writeFileSync(path.join(OUT, 'records.json'), JSON.stringify(all, null, 1), 'utf8');
  console.log('已写出 ' + path.join(OUT, 'records.json'));
}
