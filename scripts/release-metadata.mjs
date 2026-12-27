// Run from any directory after a Cargo release bump. Validate both READMEs without fetching images.
import { readFileSync, writeFileSync, statSync } from 'node:fs';
import assert from 'node:assert/strict';
const file = path => new URL('../'+path,import.meta.url);
const read = name => readFileSync(file(name),'utf8');
const check = process.argv.includes('--check');
const manifest = read('rivet/core/Cargo.toml');
const version = manifest.match(/^version = "([0-9]+\.[0-9]+\.[0-9]+)"$/m)[1];
const edition = manifest.match(/^edition = "([0-9]+)"$/m)[1];
const tagIndex = process.argv.indexOf('--tag');
if (tagIndex !== -1) {
  assert.ok(check, 'Use --check with --tag');
  assert.equal(process.argv[tagIndex + 1], 'v' + version, 'Tag must match the Cargo version');
}
const badges = [
  ['CHANGELOG.md', 'Version ' + version, 'version-v' + version + '-1F3A4D?style=flat'],
  ['rivet/core/Cargo.toml', 'Rust ' + edition, 'Rust-' + edition + '-24292F?style=flat&logo=rust'],
  ['rivet/web', 'JavaScript', 'JavaScript-323330?style=flat&logo=javascript'],
  ['docs/rivet-guide.md', 'HTML5', 'HTML5-D04423?style=flat&logo=html5&logoColor=white'],
];
const badgeRow = badges.map(([href, alt, path]) =>
  '  <a href="' + href + '"><img src="https://img.shields.io/badge/' +
  path.replaceAll('&', '&amp;') + '" alt="' + alt + '"></a>').join('\n');
for (const name of ['README.md', 'README.ko.md']) {
  const text = read(name);
  const row = /(<h1[^>]*>(?:RIVET|<img [^>]*alt="RIVET[^"]*"[^>]*>)<\/h1>\s*<p align="center">\n)[\s\S]*?(\n<\/p>)/;
  assert.ok(row.test(text), 'Missing badge row in ' + name);
  const updated = text.replace(row, '$1' + badgeRow + '$2');
  if (check) assert.ok(updated === text, 'Run node scripts/release-metadata.mjs to refresh ' + name);
  else if (updated !== text) writeFileSync(file(name), updated);
}
if(check){
  for(const path of ['rivet/core/Cargo.lock','examples/rust-consumer/Cargo.lock']){
    assert.ok(read(path).includes('name = "rivet-core"\nversion = "'+version+'"'),path);
  }
  const latest=read('CHANGELOG.md').match(/^## (\d+\.\d+\.\d+) /m);
  assert.equal(latest?.[1],version,'Newest changelog entry must match '+version);
  for(const name of ['README.md','README.ko.md']){
    const text=read(name);
    for (const asset of ['rivet/web/guide.html',
      'docs/images/rivet-assessment'+(name==='README.md'?'-en':'')+'.svg',
      'docs/images/rivet-scoring'+(name==='README.md'?'-en':'')+'.svg',
      'docs/images/rivet-architecture'+(name==='README.md'?'-en':'')+'.svg']){
      assert.ok(text.includes(asset) && statSync(file(asset)).size > 0, name+' needs '+asset);
    }
  }
}
console.log('RIVET v'+version+' / '+badges.length+' README badges '+(check?'checked':'written'));
