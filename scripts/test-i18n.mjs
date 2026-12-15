import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';
import { build } from 'esbuild';
import { parse } from '@babel/parser';
const zh = JSON.parse(fs.readFileSync('src/locales/zh-CN.json', 'utf8'));
const en = JSON.parse(fs.readFileSync('src/locales/en.json', 'utf8'));
assert.deepEqual(Object.keys(zh).sort(), Object.keys(en).sort(), 'locale key parity');
const placeholders = s => [...s.matchAll(/\{(\w+)\}/g)].map(m => m[1]).sort();
for (const key of Object.keys(zh)) {
  assert.ok(en[key].trim(), `Missing English: ${key}`);
  assert.deepEqual(placeholders(zh[key]), placeholders(en[key]), `Placeholders: ${key}`);
}
const source = fs.readFileSync('src/main.tsx', 'utf8');
const ast = parse(source, {sourceType:'module', plugins:['typescript','jsx']});
function walk(node) {
  if (node.type === 'CallExpression' && node.callee.name === 't' && node.arguments[0]?.type === 'StringLiteral') {
    assert.ok(Object.hasOwn(zh, node.arguments[0].value), `Unknown translation key: ${node.arguments[0].value}`);
  }
  if (node.type === 'JSXText' && /\p{Script=Han}/u.test(node.value)) {
    assert.equal(node.value.trim(), '简体中文', 'Untranslated JSX text');
  }
  for (const v of Object.values(node)) {
    if (Array.isArray(v)) v.forEach(n => n && typeof n === 'object' && walk(n));
    else if(v && typeof v === 'object' && v.type) walk(v);
  }
}
walk(ast);
const bundled = await build({entryPoints:['src/i18n.ts'], bundle:true, platform:'node', format:'cjs', write:false});
const context = {module:{exports:{}}};
vm.runInNewContext(bundled.outputFiles[0].text, context);
const {translate:t, describe:d, resolveLocale:r} = context.module.exports;
assert.equal(r('system','zh-Hant-TW'), 'zh-CN');
assert.equal(r('system','de-DE'), 'en');
assert.equal(r('en','zh-CN'), 'en');
assert.equal(r('zh-CN','en-US'), 'zh-CN');
assert.equal(t('en','删除 {name}', {name:'中文 app ${port}'}), 'Remove 中文 app ${port}');
assert.equal(t('zh-CN','删除 {name}', {name:'Demo'}), '删除 Demo');
assert.ok(t('en','使用前台常驻命令。支持 ${port} 占位符；现有服务的依赖需已准备好。').includes('${port}'));
assert.equal(t('en','unknown'), 'unknown');
// Engine messages are rendered from their code, at every nesting level.
const m = (code, params = {}) => ({code, params, message: `<${code}>`});
assert.equal(d('en', m('http_check_failed')), 'HTTP check failed');
assert.equal(d('en', m('stage_install_step', {step:'2', total:'3'})), 'Installation step 2/3');
const conflict = m('port_in_use_by', {port:'3000', owners:'node (PID 42, IPv6 *:3000)'});
assert.ok(d('en', conflict).startsWith('Port 3000 is already in use by node (PID 42'));
assert.ok(d('zh-CN', conflict).startsWith('端口 3000 已被占用：node (PID 42'));
assert.ok(d('en', m('startup_failed', {exit:'exit status: 1', error:conflict})).startsWith('Startup failed (exit status: 1): Port 3000'));
assert.equal(d('en', m('operation_cancelled', {error: m('install_cancelled')})), 'Operation cancelled: Installation cancelled');
assert.equal(d('en', m('step_failed', {label: m('stage_install_step', {step:'1', total:'2'}), exit:'exit status: 7'})), 'Installation step 1/2 failed (exit status: 7); see the logs');
assert.equal(d('en', m('placeholder_unsupported', {placeholder:'${unknown}'})), 'Unsupported placeholder: ${unknown}');
assert.equal(d('en', m('raw', {text:'disk full'})), 'disk full');
assert.equal(d('en', m('update.check_failed', {error:'HTTP 403'})), 'Update check failed: HTTP 403');
// Unknown codes fall back to the English message the engine sent.
assert.equal(d('zh-CN', m('some_future_code')), '<some_future_code>');
// UI keys translate; anything else is shown unchanged.
assert.equal(d('en', '复制失败，请手动复制地址'), 'Copy failed. Please copy the address manually.');
assert.equal(d('en', 'raw unknown 中文 error'), 'raw unknown 中文 error');
assert.equal(d('en', 'toString'), 'toString');
assert.equal(d('en', null), '');
const engineCatalog = JSON.parse(fs.readFileSync('crates/flint-core/messages.json', 'utf8'));
for (const [code, texts] of Object.entries(engineCatalog)) {
  assert.ok(texts.en.trim() && texts['zh-CN'].trim(), `Missing text: ${code}`);
  assert.deepEqual(placeholders(texts['zh-CN']), placeholders(texts.en), `Placeholders: ${code}`);
}
// Catalog packages are written in English; descriptions and release notes
// are keys the UI translates, and every category has a label.
const packages=fs.readdirSync('registry').filter(f=>f.endsWith('.json')).map(f=>JSON.parse(fs.readFileSync(`registry/${f}`,'utf8'))).filter(p=>p.releases); // node.json holds Node pins, not a package
assert.ok(packages.length>0, 'No catalog packages');
// The label and help of each on/off setting in a recipe's `options` block.
function recipeOptionText(id) {
  const file=`registry/${id}.recipe.yaml`;
  if(!fs.existsSync(file)) return [];
  const block=fs.readFileSync(file,'utf8').split(/^options:\n/m)[1]?.split(/^\S/m)[0] ?? '';
  return [...block.matchAll(/^\s+(?:label|help):\s*(.+)$/gm)].map(m=>m[1].trim().replace(/^"(.*)"$/,'$1'));
}
for(const p of packages) {
  for(const value of [p.name,p.description,...p.releases.flatMap(r=>[r.label,r.notes])]) {
    assert.ok(!/\p{Script=Han}/u.test(value), `Catalog text must be English: ${value}`);
  }
  for(const value of [p.description,...(p.licenseNote?[p.licenseNote]:[]),...recipeOptionText(p.id),...p.releases.map(r=>r.notes)]) {
    // Built-in translations, or the package's own (`translations`).
    assert.ok(Object.hasOwn(zh,value) || Object.hasOwn(p.translations?.['zh-CN'] ?? {},value), `Untranslated catalog: ${value}`);
  }
  for(const c of p.categories) assert.ok(Object.hasOwn(zh,`category.${c}`), `Unlabelled category: ${c}`);
}
console.log(`i18n checks passed: ${Object.keys(en).length} UI messages, ${Object.keys(engineCatalog).length} engine messages, interpolation, nesting, fallback, JSX, and catalog coverage.`);
