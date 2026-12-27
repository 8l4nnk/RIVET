// Generate public examples from frozen synthetic fixtures. Never read a run directory.
import { createHash } from 'node:crypto';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { deepStrictEqual, equal } from 'node:assert/strict';
const root = new URL('../rivet/core/fixtures/', import.meta.url);
const file = name => new URL(name, root);
const load = name => JSON.parse(readFileSync(file(name), 'utf8'));
const canonical = value => {
  if (Array.isArray(value)) return value.map(canonical);
  if (!value || typeof value !== 'object') return value;
  return Object.fromEntries(Object.keys(value).sort().map(k => [k, canonical(value[k])]));
};
const hash = value => createHash('sha256').update(JSON.stringify(canonical(value))).digest('hex');
const verify = process.argv.includes('--check');
if (!verify) mkdirSync(file('guide/'), {recursive:true});
function save(name, value) {
  if (verify) return deepStrictEqual(load('guide/' + name), value, name);
  writeFileSync(file('guide/' + name), JSON.stringify(value, null, 2) + '\n');
}
save('normal.json', load('normal.json'));
save('assessment.json', load('scoring/assessment.json'));
const bounty = load('bounty-triage-observe-demo.json');
bounty.contract_sha256 = hash(bounty.contract);
save('bounty.json', bounty);
const panel = load('bounty-model-panel-demo.json');
const c = panel.contract;
equal(panel.source,'fixture');
c.model_panel.input_check_scope = 'per_input_decision';
c.inputs = c.pairs.map(({evaluation, ...rest}) => ({...rest, input:evaluation}));
delete c.pairs;
panel.input_checks = c.inputs.map(({id, input}) => {
  const rows = panel.observations.filter(o => o.pair_id === id);
  const decision = rows[0].input_check.decision;
  equal(rows.length, 25);
  for (const row of rows) {
    equal(row.input_check.decision, decision);
    deepStrictEqual(row.input, input);
    row.input_id = id;
    delete row.pair_id;
    delete row.input_check;
    row.response_sha256 = hash({fixture:true, id, configuration:row.configuration_id,
                                repeat:row.repeat, plan:row.plan.sha256});
  }
  const version = c.configurations[0].input_check_version;
  return {input_id:id, input, input_check_version:version,
    check:{decision, evidence_sha256:hash({fixture:true,id,input,version,decision})}};
});
panel.contract_sha256 = hash(c);
save('model-panel.json', panel);
