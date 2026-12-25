// 下载 2027 国考外链图片（含公式图）到 09-附件/国考/2027/网络图，重写 md 为 ![[本地路径]]
const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');

const Vault = 'E:\\考公全库_v3.46_明文';
const imgDir = path.join(Vault, '09-附件', '国考', '2027', '网络图');
fs.mkdirSync(imgDir, { recursive: true });
const urls = JSON.parse(fs.readFileSync('d:\\TK\\trae\\kg\\tools\\2027\\image_urls.json', 'utf8'));

const nameOf = (u) => {
  const h = crypto.createHash('sha256').update(u, 'utf8').digest('hex').slice(0, 24);
  const m = u.match(/\.(jpg|jpeg|png|gif|webp)(?:\?|$)/i);
  return `${h}.${m ? m[1].toLowerCase() : 'png'}`;
};
const localOf = (u) => `09-附件/国考/2027/网络图/${nameOf(u)}`;

(async () => {
  const cache = {};
  let ok = 0, fail = 0;
  const queue = [...urls];
  const workers = Array.from({ length: 8 }, async () => {
    while (queue.length) {
      const u = queue.shift();
      const fp = path.join(imgDir, nameOf(u));
      if (fs.existsSync(fp) && fs.statSync(fp).size > 0) { cache[u] = localOf(u); ok++; continue; }
      try {
        const ctrl = new AbortController();
        const timer = setTimeout(() => ctrl.abort(), 30000);
        const res = await fetch(u, { signal: ctrl.signal, headers: { 'User-Agent': 'Mozilla/5.0' } });
        clearTimeout(timer);
        if (!res.ok) throw new Error('HTTP ' + res.status);
        const buf = Buffer.from(await res.arrayBuffer());
        if (buf.length < 20) throw new Error('too small');
        fs.writeFileSync(fp, buf);
        cache[u] = localOf(u); ok++;
      } catch (e) {
        cache[u] = null; fail++;
        console.log(`FAIL ${u.slice(0, 110)} :: ${e.message}`);
      }
      if ((ok + fail) % 50 === 0) console.log(`进度 ${ok + fail}/${urls.length}`);
    }
  });
  await Promise.all(workers);
  console.log(`下载完成: 成功 ${ok} 失败 ${fail}`);

  // 重写 md
  const roots = [
    path.join(Vault, '02-地区', '全国', '2027'),
    path.join(Vault, '04-材料', '全国', '2027'),
  ];
  const files = [];
  for (const r of roots) {
    const walk = (d) => {
      for (const e of fs.readdirSync(d, { withFileTypes: true })) {
        const p = path.join(d, e.name);
        if (e.isDirectory()) walk(p);
        else if (e.name.endsWith('.md')) files.push(p);
      }
    };
    if (fs.existsSync(r)) walk(r);
  }
  let rewritten = 0, missing = 0;
  for (const f of files) {
    let t = fs.readFileSync(f, 'utf8');
    const refs = new Set();
    let changed = false;
    t = t.replace(/!\[[^\]]*\]\((https?:\/\/[^)\s]+)\)/g, (whole, u) => {
      const local = cache[u];
      if (local) { refs.add(local); changed = true; return `![[${local}]]`; }
      missing++;
      return whole;
    });
    if (changed) {
      if (refs.size) {
        const ins = [...refs].map(r => `- ${r}`).join('\n');
        t = t.replace(/^asset_refs: \[\]$/m, `asset_refs:\n${ins}`);
      }
      fs.writeFileSync(f, t, 'utf8');
      rewritten++;
    }
  }
  console.log(`重写 md ${rewritten} 个；仍留外链 ${missing} 处`);
  fs.writeFileSync('d:\\TK\\trae\\kg\\tools\\2027\\image_cache.json', JSON.stringify(cache, null, 1), 'utf8');
})();
