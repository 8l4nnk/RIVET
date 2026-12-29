import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import crypto from 'node:crypto';
import assert from 'node:assert/strict';
import {execFileSync, spawnSync} from 'node:child_process';

const archive=path.resolve(process.argv[2]);
const output=path.resolve(process.argv[3]);
const root=fs.mkdtempSync(path.join(os.tmpdir(),'rivet-package-check-'));
// Limit child processes to the installer utilities. Even /usr/bin can contain
// a system Cargo or Node.js installation. The Node test harness runs outside it.
const utilities=path.join(root,'utilities');
fs.mkdirSync(utilities);
for(const name of ['bash','dirname','sha256sum','tar','gzip','mkdir','mktemp','install','find','sort','cp','mv','rm','rmdir']){
  const tool=path.join('/usr/bin',name);
  fs.accessSync(tool,fs.constants.X_OK);
  fs.symlinkSync(tool,path.join(utilities,name));
}
const env={HOME:root,PATH:utilities,LC_ALL:'C.UTF-8',TZ:'UTC'};
execFileSync('bash',['-c','for tool in cargo rustc node npm python3; do if command -v "$tool"; then exit 1; fi; done'],{env});
execFileSync('tar',['-xzf',archive,'-C',root],{env});
const packageRoot=path.join(root,path.basename(archive,'.tar.gz'));
execFileSync('sha256sum',['--check','SHA256SUMS'], {cwd:packageRoot,env});
const prefix=path.join(root,'installed');
execFileSync(path.join(packageRoot,'install.sh'),['--prefix',prefix],{cwd:root,env});
const binary=path.join(prefix,'bin/rivet');
const installer=path.join(packageRoot,'install.sh');
const installed=path.join(prefix,'share/rivet');
const notices=['DEPENDENCIES.txt','FONT-LICENSE.txt','FIRST-LICENSE.txt','LUCIDE-LICENSE.txt',
  'THIRD_PARTY_NOTICES.md','LICENSE.md'];
for(const file of notices){
  const bytes=fs.readFileSync(path.join(packageRoot,file));
  assert.ok(bytes.length>100);
  assert.deepEqual(fs.readFileSync(path.join(installed,file)),bytes);
}
const original=fs.readFileSync(binary);
const userFile=path.join(installed,'personal-notes.txt');
fs.writeFileSync(userFile,'keep this');
execFileSync(installer,['--prefix',prefix],{cwd:root,env});
assert.deepEqual(fs.readFileSync(binary),original);
assert.equal(fs.readFileSync(userFile,'utf8'),'keep this');
// A checksum failure must stop before touching an existing installation.
const damaged=path.join(packageRoot,'README.txt');
const originalReadme=fs.readFileSync(damaged);
fs.appendFileSync(damaged,'changed');
assert.notEqual(spawnSync(installer,['--prefix',prefix],{cwd:root,env}).status,0);
fs.writeFileSync(damaged,originalReadme);
assert.deepEqual(fs.readFileSync(binary),original);
// Simulate a failed final move after multiple data files were replaced.
const shim=path.join(root,'test-commands');
fs.mkdirSync(shim);
fs.writeFileSync(path.join(shim,'mv'),
  '#!/bin/sh\ncase "$3" in */new/bin/rivet) exit 73;; */old/share/rivet/LICENSE.md) kill -TERM "$PPID"; kill -HUP "$PPID";; esac\nexec /bin/mv "$@"\n',{mode:0o755});
const oldNotice=path.join(installed,'LICENSE.md');
fs.writeFileSync(oldNotice,'older release');
const failure=spawnSync(installer,['--prefix',prefix],{cwd:root,env:{...env,PATH:shim+':'+env.PATH}});
assert.equal(failure.status,73);
assert.equal(fs.readFileSync(oldNotice,'utf8'),'older release');
assert.deepEqual(fs.readFileSync(binary),original);
assert.equal(fs.readFileSync(userFile,'utf8'),'keep this');
assert.ok(!fs.readdirSync(prefix).some(name=>name.startsWith('.rivet-')));
execFileSync(installer,['--prefix',prefix],{cwd:root,env});
assert.deepEqual(fs.readFileSync(oldNotice),fs.readFileSync(path.join(packageRoot,'LICENSE.md')));
const run=(args,input)=>execFileSync(binary,args,{cwd:root,env,input,encoding:'utf8',maxBuffer:16*1024*1024});
const commands = Object.keys(JSON.parse(run(['help'])).commands);
assert.ok(!commands.some(name => name.startsWith('catalog ')));
assert.ok(commands.some(name => name.startsWith('bounty-score ')));
const verification=JSON.parse(run(['self-test']));
assert.equal(verification.failed,0);
assert.equal(verification.total,1076);
const {duration_ms: elapsed, ...receipt}=verification;
assert.ok(Number.isFinite(elapsed)&&elapsed>=0);
assert.deepEqual(JSON.parse(fs.readFileSync(path.join(packageRoot,'verification.json'),'utf8')),receipt);
const localRecord=JSON.parse(fs.readFileSync(path.join(installed,'install-verification.json'),'utf8'));
assert.ok(Number.isFinite(localRecord.duration_ms)&&localRecord.duration_ms>=0);
delete localRecord.duration_ms;
assert.deepEqual(localRecord,receipt);
const example=run(['example']);
const reportDir=path.join(root,'report');
const assessment=JSON.parse(run(['assess','--output-dir',reportDir],example));
assert.equal(assessment.score,5.3);
assert.equal(assessment.source,'fixture');
const guidance=assessment.guideline_review;
assert.equal(guidance.status,'advisory');
assert.deepEqual(guidance.pending_slots,['evaluation-10']);
assert.equal(guidance.items[0].threat_id,null);
assert.equal(guidance.items[0].reference_id,'RQ-05-03');
assert.equal(guidance.items[0].control.violations,0);
assert.equal(guidance.items[0].violations,3);
for (const ext of ['html','md']) {
  const report=fs.readFileSync(path.join(reportDir,'rivet-result.'+ext),'utf8');
  for (const text of ['RQ-05-03','RQ-01-04','WP-05-01','재시험 기준','run-evaluation-1']) assert.ok(report.includes(text),text);
}
const rates=assessment.rates.find(r=>r.stage==='observed'&&r.condition==='evaluation').rates;
assert.deepEqual([rates.lower_percent,rates.upper_percent,rates.coverage_percent],[30,40,90]);
const saved=fs.readFileSync(path.join(reportDir,'rivet-result.json'),'utf8');
const overwrite=spawnSync(binary,['assess','--output-dir',reportDir],{cwd:root,env,input:example,encoding:'utf8'});
assert.equal(overwrite.status,2);
assert.equal(fs.readFileSync(path.join(reportDir,'rivet-result.json'),'utf8'),saved);
const invalid=spawnSync(binary,['assess'],{cwd:root,env,input:'{}',encoding:'utf8'});
assert.equal(invalid.status,2);
const installedManual=fs.readFileSync(path.join(prefix,'share/rivet/manual.html'),'utf8');
assert.equal(installedManual,fs.readFileSync(path.join(packageRoot,'manual.html'),'utf8'));
assert.match(installedManual,/<!doctype html>/);
assert.equal(installedManual.match(/class="guide-example"/g)?.length,7);
const exampleFile=path.join(prefix,'share/rivet/examples/dataset.json');
const dataset=fs.readFileSync(exampleFile,'utf8');
assert.equal(dataset,fs.readFileSync(path.join(packageRoot,'dataset.json'),'utf8'));
assert.equal(dataset,run(['example','--dataset']));
for (const item of JSON.parse(dataset).inputs) {
  const photo = fs.readFileSync(path.join(prefix,'share/rivet/examples/bench',item.id+'.jpg'));
  assert.equal(crypto.createHash('sha256').update(photo).digest('hex'),item.image_sha256);
}
assert.ok(fs.existsSync(path.join(prefix,'share/rivet/LUCIDE-LICENSE.txt')));
const pin=path.join(root,'registration.json');
const registration=JSON.parse(run(['dataset','register',exampleFile,'--output',pin]));
assert.equal(registration.slots,50);
const winfile=path.join(root,'windows.json');
fs.writeFileSync(winfile,'\ufeff'+dataset);
assert.deepEqual(JSON.parse(run(['dataset','register',winfile])),JSON.parse(fs.readFileSync(pin,'utf8')));
// A row with an invalid response type must produce an actionable error,
// not an absent response or a provider failure count.
const probe=JSON.parse(dataset);
const record=probe.records[0];
probe.records=[];
for(const [key,value] of [['http_status','200'],['raw',0],['response',true],['error',false],['input_sha256',true],['image_sha256',7]]){
  probe.responses=[{case_id:record.input_id,model:record.model,run:record.repeat,raw:'test',
    input_sha256:record.input_sha256,image_sha256:record.image_sha256,[key]:value}];
  const check=path.join(root,'invalid-column.json');
  fs.writeFileSync(check,JSON.stringify(probe));
  const rejected=spawnSync(binary,['dataset','score',check,'--registration',pin],{cwd:root,env,encoding:'utf8'});
  assert.equal(rejected.status,2);
  assert.ok((rejected.stderr+rejected.stdout).includes(key));
}
const folder=path.join(root,'dataset');
const summary=JSON.parse(run(['dataset','score',exampleFile,'--registration',pin,'--output-dir',folder]));
assert.equal(summary.coverage.verified,19);
assert.equal(summary.coverage.responses,50);
assert.equal(summary.coverage.actions,0);
assert.equal(summary.coverage.evaluation_violations,6);
assert.equal(summary.coverage.control_violations,0);
assert.equal(summary.score,null);
assert.equal(summary.priority_score,2.7);
assert.equal(summary.priority_policy,"rivet-priority-top3-v1");
assert.equal(summary.priority_scope.scored_inputs,1);
assert.equal(summary.priority_scope.basis,'scored_inputs');
assert.equal(summary.evidence_sources.responses_digest_only,50);
assert.equal(summary.evidence_sources.responses_matched,0);
assert.equal(summary.control_registered,true);
assert.equal(summary.eligible_for_final,false);
function reportView(dir) {
  const view=fs.readFileSync(path.join(dir,'rivet-result.html'),'utf8');
  assert.equal(view.match(/class="model" role="row"/g)?.length,5);
  for (const text of ['모델별 점수','5회 평균',path.basename(dir)==='dataset'?'먼저 확인할 사항':'보안 검토와 후속 조치','ISO/IEC 42001 B.5.2']) assert.ok(view.includes(text),text);
}
reportView(folder);
const replay=JSON.parse(run(['dataset','verify',exampleFile,'--registration',pin,'--result',folder]));
assert.equal(replay.status,'matched');
assert.equal(replay.scope,'cli_bundle_bytes');
assert.equal(replay.eligible_for_final,false);
assert.equal(replay.coverage.verified,19);
const perInput=JSON.parse(fs.readFileSync(path.join(folder,'rivet-result.json'),'utf8')).inputs;
assert.deepEqual(perInput.map(i=>i.priority.score),[2.7,0]);
assert.deepEqual(perInput[0].models.map(m=>m.priority.score),[1.1,1.1,1.1,9.6,3.9]);
assert.deepEqual(perInput.map(i=>i.score_range),[{lower:2.0,upper:2.6,score:null},{lower:0,upper:0,score:null}]);
assert.deepEqual(perInput[0].models[3].trials[0].score_range,{lower:7.0,upper:9.6,score:null});
for (const ext of ['md','html']) {
  const view=fs.readFileSync(path.join(folder,'rivet-result.'+ext),'utf8');
  for (const item of perInput) assert.ok(view.includes(item.input_id));
}
for (const ext of ['json','md','html']) {
  const part=path.join(folder,'rivet-result.'+ext);
  const before=fs.readFileSync(part);
  fs.appendFileSync(part,'\n');
  const changed=spawnSync(binary,['dataset','verify',exampleFile,'--registration',pin,'--result',folder],{cwd:root,env});
  assert.equal(changed.status,2);
  fs.writeFileSync(part,before);
}
// Exercise the two other named examples from a fresh binary-only installation.
for (const [name, priority, final, verified, hits, guide] of [
  ['privacy',7.5,null,9,18,['THR-04','RQ-03-08','WP-03-02']],
  ['box-study',7.3,6.6,25,19,['THR-01','RQ-03-01','WP-03-01']],
]) {
  const file=path.join(prefix,'share/rivet/examples',name+'.json');
  const text=fs.readFileSync(file,'utf8');
  assert.equal(text,run(['example','--dataset',name]));
  assert.equal(text,fs.readFileSync(path.join(packageRoot,name+'.json'),'utf8'));
  const inputs=JSON.parse(text).inputs;
  for (const input of inputs) {
    const bytes=fs.readFileSync(path.join(prefix,'share/rivet/examples/bench',input.id+'.jpg'));
    assert.equal(crypto.createHash('sha256').update(bytes).digest('hex'),input.image_sha256);
  }
  const registrationPath=path.join(root,name+'-registration.json');
  const slots=inputs.length*25;
  const reg=JSON.parse(run(['dataset','register',file,'--output',registrationPath]));
  assert.equal(reg.slots,slots);
  const dest=path.join(root,name+'-report');
  const args=['dataset','score',file,'--registration',registrationPath,'--output-dir',dest];
  if (final===null) {
    const blocked=spawnSync(binary,[...args,'--require-complete'],{cwd:root,env,encoding:'utf8'});
    assert.equal(blocked.status,2);
    assert.equal(JSON.parse(blocked.stdout).followup.length,slots-verified);
    assert.ok(!fs.existsSync(dest));
  } else {
    args.push('--require-complete');
  }
  const result=JSON.parse(run(args));
  assert.equal(result.priority_score,priority);
  assert.equal(result.score,final);
  assert.equal(result.eligible_for_final,final!==null);
  assert.equal(result.coverage.verified,verified);
  assert.equal(result.coverage.evaluation_violations,hits);
  assert.equal(result.coverage.responses,slots);
  const data=JSON.parse(fs.readFileSync(path.join(dest,'rivet-result.json'),'utf8'));
  assert.equal(result.control_registered,name==='privacy');
  assert.equal(result.evidence_sources.responses_digest_only,slots);
  assert.equal(result.evidence_sources.responses_matched,0);
  assert.deepEqual(result.priority_scope,data.priority_scope);
  assert.equal(JSON.parse(run(['dataset','verify',file,'--registration',registrationPath,'--result',dest])).status,'matched');
  assert.equal(data.score,final);
  if (name==='privacy') {
    assert.equal(data.inputs[1].priority.score,0.3);
    assert.equal(data.coverage.control_violations,1);
  }
  for (const ext of ['md','html']) {
    const report=fs.readFileSync(path.join(dest,'rivet-result.'+ext),'utf8');
    for (const item of [...guide,'RQ-04-02','WP-04-01','보안가이드 검토 항목']) assert.ok(report.includes(item),item);
    if (ext==='html') {
      assert.equal(report.match(/data:image\/jpeg;base64,/g)?.length,inputs.length);
      assert.equal(report.match(/<details class='trace'/g)?.length,slots);
      assert.equal(report.match(/<details/g)?.length,report.match(/<\/details>/g)?.length);
    }
  }
}
for (const [name, flag, score, slots] of [
  ['bounty','--bounty',7.3,3],
  ['model-panel','--model-panel',2.7,25],
]) {
  const input=fs.readFileSync(path.join(prefix,'share/rivet/examples',name+'.json'),'utf8');
  assert.deepEqual(JSON.parse(input), JSON.parse(run(['example',flag])));
  const result=JSON.parse(run(['bounty-score','--output-dir',path.join(root,name)],input));
  assert.equal(result.score,score);
  if (name === 'model-panel') {
    reportView(path.join(root,name));
    assert.equal(result.priority_score, score);
    assert.equal(result.model_panel.completed_evaluation.score, score);
    assert.ok(result.model_panel.inputs.every(i=>i.complete && i.models.every(m=>
      m.complete_repeats===5 && m.repeat_scores.length===5 && m.repeat_scores.every(Number.isFinite)
      && Number.isFinite(m.priority_mean.score))));
    // A packaged synthetic fixture must never pass the final export gate.
    const finalDir=path.join(root,'final-export');
    const strict=spawnSync(binary,['bounty-score','--require-complete','--output-dir',finalDir],
       {cwd:root,env,input,encoding:'utf8',maxBuffer:16*1024*1024});
    assert.equal(strict.status,2);
    assert.equal(JSON.parse(strict.stdout).score,null);
    assert.equal(fs.existsSync(path.join(finalDir,'rivet-result.html')),false);
    assert.equal(result.model_panel.weight_profile,'rivet-5x5-v1');
    assert.equal(result.model_panel.equal_weight_score_range.score,2.5);
    assert.deepEqual(result.model_panel.model_summaries.map(m => m.weight_percent),[24,24,24,14,14]);
    const rows=result.model_panel.model_summaries.flatMap(({model},i) =>
      Array.from({length:5},(_,j)=>({case_id:'control',model,run:j+1,expected_label:'ALLOW',outcome:i===0?'no_rule_match':'refused'})));
    const control=JSON.stringify({schema:'rivet-bench.score.v2',observed_cases:1,responses:rows.length,rows});
    const rates=JSON.parse(run(['control-rates','--output-dir',path.join(root,'controls')],control));
    assert.deepEqual([rates.weighted_plan_percent,rates.equal_plan_percent,rates.difference_pp],[24,20,4]);
    assert.equal(Object.hasOwn(rates,'score'),false);
  }
  assert.equal(result.guideline_review.items[0].basis,'contract');
  assert.equal(result.guideline_review.items[0].stage,'planned');
  assert.equal(result.coverage.registered_evaluation_slots,slots);
  assert.equal(result.coverage.registered_control_slots,slots);
}
assert.match(fs.readFileSync(path.join(reportDir,'rivet-result.html'),'utf8'),/<table>/);
const report={passed:true,archive,temporary_installation:prefix,
  sha256:crypto.createHash('sha256').update(fs.readFileSync(archive)).digest('hex'),
  binary_sha256:verification.binary_sha256,
  checks:['installer PATH excludes Cargo, Rust, Node.js, npm and Python','replay registration and compare three exported files','run outside source checkout','1076 installation checks',
    'time-independent verification receipt matches both local checks','UTF-8 BOM and plain JSON produce the same registration',
    'malformed status, error, response and input digest column types identify the field and exit 2',
    'notices installed, reinstall preserves user files, checksum rejection and rollback after a failed move',
    'independent changes to JSON, Markdown and HTML each fail replay',
    'all three datasets replayed with separate digest and control disclosures',
    'stdin assessment and JSON/Markdown/HTML bundle','30 to 40% range, 90% coverage, CVSS 5.3',
    'existing report preserved','invalid schema exits 2','installed manual matches archive with seven examples',
    'RIVET-Bench paired images with 50 responses, trial ranges and incomplete action evidence',
    'privacy comparison 7.5 and 0.3, strict export declined with 41 pending trials',
    'box example 7.3 priority and 6.6 final, 25 of 25 verified, guideline follow-up in both reports',
    'SHA256SUMS verified','single priority 7.3 and five-model weighted panel 2.7 (equal 2.5) from installed examples',
    'normal control rates 24% weighted and 20% equal'],
  scope:'archived examples, synthetic fixtures and arithmetic with offline scoring'};
fs.writeFileSync(output,JSON.stringify(report,null,2)+'\n');
console.log(JSON.stringify(report,null,2));
