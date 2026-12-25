const { DatabaseSync } = require('node:sqlite');
const db = new DatabaseSync('C:\\Users\\10784\\AppData\\Roaming\\com.akaogong.desktop\\user.sqlite', { readOnly: true });
console.log(db.prepare("SELECT sql FROM sqlite_master WHERE name='sessions'").get().sql);
const rows = db.prepare('SELECT * FROM sessions').all();
console.log('rows=', rows.length);
for (const r of rows) {
  const o = { ...r };
  if (typeof o.payload === 'string' && o.payload.length > 300) o.payload = o.payload.slice(0, 300) + '...';
  if (typeof o.questions === 'string' && o.questions.length > 300) o.questions = o.questions.slice(0, 300) + '...';
  console.log(JSON.stringify(o, null, 1));
}
console.log('invalidations=', db.prepare('SELECT COUNT(*) AS n FROM session_invalidations').get().n);
