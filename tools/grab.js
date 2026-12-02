// Print the balanced {...}/[...] literal that follows each tag in a file.
const fs = require('fs');
const [, , file, ...tags] = process.argv;
const s = fs.readFileSync(file, 'utf8');
for (const tag of tags) {
  const i = s.indexOf(tag);
  if (i < 0) { console.log('#### ' + tag + ' NOTFOUND'); continue; }
  let j = i + tag.length;
  while (s[j] !== '{' && s[j] !== '[') j++;
  const open = s[j], close = open === '{' ? '}' : ']';
  let d = 0, q = null, k = j;
  for (; k < s.length; k++) {
    const c = s[k];
    if (q) { if (c === '\\') { k++; continue; } if (c === q) q = null; continue; }
    if (c === "'" || c === '"' || c === '`') { q = c; continue; }
    if (c === '{' || c === '[') d++;
    else if (c === '}' || c === ']') { d--; if (!d) break; }
  }
  console.log('#### ' + tag);
  console.log(s.slice(i, k + 1));
}
