const { DatabaseSync } = require('node:sqlite');
const db = new DatabaseSync('C:\\Users\\10784\\AppData\\Roaming\\com.akaogong.desktop\\user.sqlite', { readOnly: true });
const tables = db.prepare("SELECT name FROM sqlite_master WHERE type='table'").all();
console.log('tables:', tables.map(t => t.name).join(','));
for (const t of tables) {
  try {
    const c = db.prepare(`SELECT COUNT(*) AS n FROM "${t.name}"`).get();
    console.log(t.name, c.n);
  } catch (e) { console.log(t.name, 'ERR', e.message); }
}
