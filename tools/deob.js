// Static string-table deobfuscator for javascript-obfuscator output.
// Only the string-array, decoder and rotation snippets run, inside an empty vm context.
const fs = require('fs'), vm = require('vm');
const [, , inFile, outFile, arrFn, decFn] = process.argv;
const src = fs.readFileSync(inFile, 'utf8');

function extractFn(name) {
  const start = src.indexOf('function ' + name + '(');
  if (start < 0) throw new Error('no ' + name);
  // walk braces, skipping strings
  let i = src.indexOf('{', start), depth = 0, q = null;
  for (; i < src.length; i++) {
    const c = src[i];
    if (q) { if (c === '\\') { i++; continue; } if (c === q) q = null; continue; }
    if (c === "'" || c === '"' || c === '`') { q = c; continue; }
    if (c === '{') depth++;
    else if (c === '}') { depth--; if (depth === 0) return src.slice(start, i + 1); }
  }
  throw new Error('unterminated ' + name);
}
const arrSrc = extractFn(arrFn), decSrc = extractFn(decFn);
// rotation IIFE: "(function(_0x..,_0x..){...}(ARRFN,0x....));"
const rotRe = new RegExp('\\(function\\(_0x[0-9a-f]+,_0x[0-9a-f]+\\)\\{const _0x[0-9a-f]+=' + decFn + '[\\s\\S]*?\\}\\(' + arrFn + ',0x[0-9a-f]+\\)\\)');
const rot = src.match(rotRe);
if (!rot) throw new Error('no rotation');
const ctx = vm.createContext({ parseInt });
vm.runInContext(arrSrc + ';' + decSrc + ';' + rot[0] + ';', ctx, { timeout: 5000 });
const dec = (n) => vm.runInContext(decFn + '(' + n + ')', ctx, { timeout: 1000 });

// collect aliases of the decoder
const aliases = new Set([decFn]);
let grew = true;
while (grew) {
  grew = false;
  const re = /(_0x[0-9a-f]+|a\d+_0x[0-9a-f]+)=(_0x[0-9a-f]+|a\d+_0x[0-9a-f]+)\b(?!\()/g;
  let m;
  while ((m = re.exec(src))) if (aliases.has(m[2]) && !aliases.has(m[1])) { aliases.add(m[1]); grew = true; }
}
const callRe = /\b(_0x[0-9a-f]+|a\d+_0x[0-9a-f]+)\((0x[0-9a-f]+)\)/g;
const out = src.replace(callRe, (all, name, num) => {
  if (!aliases.has(name)) return all;
  try { return JSON.stringify(dec(num)); } catch { return all; }
});
fs.writeFileSync(outFile, out);
console.log('aliases', aliases.size, 'bytes', out.length);
