const { DatabaseSync } = require('node:sqlite');
const db = new DatabaseSync('C:\\Users\\10784\\AppData\\Roaming\\com.akaogong.desktop\\user.sqlite', { readOnly: true });
const tables = db.prepare("SELECT name FROM sqlite_master WHERE type='table'").all().map(t => t.name);
console.log('tables:', tables.join(','));
for (const t of tables) {
  if (/setting|state|vault|meta|app/i.test(t)) {
    console.log('---', t, db.prepare('SELECT sql FROM sqlite_master WHERE name=?').get(t).sql);
    console.log(JSON.stringify(db.prepare(`SELECT * FROM "${t}" LIMIT 12`).all(), null, 1).slice(0, 1500));
  }
}
