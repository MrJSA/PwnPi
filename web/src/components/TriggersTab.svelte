<script>
  import { api } from '../lib/api.js';

  let { layouts = ['us'], onToast } = $props();

  let rules = $state([]);
  let sequences = $state([]);
  let loading = $state(false);
  let saving = $state(false);
  let savedScripts = $state([]);

  // New trigger rule builder state
  let ruleName = $state('');
  let eventType = $state('usb_connected');
  let eventInterface = $state('usbeth');
  let eventPin = $state(17);
  let actionType = $state('run_ducky_script');
  let actionScript = $state('Windows/Prank/ASCIIRickRoll.txt');
  let actionLayout = $state('de');
  let actionCommand = $state('');
  let actionTemplate = $state('startup');
  let actionSequenceId = $state('');
  let actionBlinkCount = $state(3);
  let actionLogMsg = $state('Trigger fired!');
  let oneShot = $state(false);

  // Sequence builder state
  let editingSeqId = $state('');
  let seqName = $state('');
  let seqSteps = $state([
    {
      enabled: true,
      delay_before_ms: 0,
      actionType: 'run_ducky_script',
      script: 'Windows/Prank/ASCIIRickRoll.txt',
      layout: 'de',
      command: '',
      template: 'startup',
      count: 3,
      message: 'Step done',
    },
  ]);

  function flattenScripts(nodes, out = []) {
    for (const n of nodes || []) {
      if (n.is_dir) flattenScripts(n.children, out);
      else out.push(n.path);
    }
    return out;
  }

  async function loadAll() {
    loading = true;
    try {
      const [r, s, tree] = await Promise.all([
        api('/api/v1/triggers'),
        api('/api/v1/sequences'),
        api('/api/v1/payloads').catch(() => ({ items: [] })),
      ]);
      rules = r || [];
      sequences = s || [];
      savedScripts = flattenScripts(tree?.items || tree || []);
      if (savedScripts.length && !actionScript) {
        actionScript = savedScripts[0];
      }
      if (sequences.length && !actionSequenceId) {
        actionSequenceId = sequences[0].id;
      }
    } catch (err) {
      onToast('Error loading triggers: ' + err.message);
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    loadAll();
  });

  // ---- Sequences helpers ----
  function makeEmptyStep() {
    return {
      enabled: true,
      delay_before_ms: 2000,
      actionType: 'run_ducky_script',
      script: savedScripts[0] || 'Windows/Prank/ASCIIRickRoll.txt',
      layout: layouts.includes('de') ? 'de' : layouts[0] || 'us',
      command: '',
      template: 'startup',
      count: 2,
      message: 'Step complete',
    };
  }

  function stepToApi(step) {
    let action;
    if (step.actionType === 'run_ducky_script') {
      action = { type: 'run_ducky_script', script: step.script.trim(), layout: step.layout };
    } else if (step.actionType === 'run_shell_script') {
      action = { type: 'run_shell_script', command: step.command.trim() };
    } else if (step.actionType === 'deploy_template') {
      action = { type: 'deploy_template', name: step.template.trim() };
    } else if (step.actionType === 'led_blink') {
      action = { type: 'led_blink', count: Number(step.count) || 2 };
    } else {
      action = { type: 'log_message', message: step.message.trim() };
    }
    return {
      enabled: Boolean(step.enabled),
      delay_before_ms: Math.max(0, Number(step.delay_before_ms) || 0),
      action,
    };
  }

  function apiToStep(s) {
    const a = s.action || {};
    return {
      enabled: s.enabled !== false,
      delay_before_ms: Number(s.delay_before_ms) || 0,
      actionType: a.type || 'run_ducky_script',
      script: a.script || savedScripts[0] || '',
      layout: a.layout || (layouts.includes('de') ? 'de' : layouts[0] || 'us'),
      command: a.command || '',
      template: a.name || 'startup',
      count: Number(a.count) || 2,
      message: a.message || '',
    };
  }

  function addStep() {
    seqSteps = [...seqSteps, makeEmptyStep()];
  }

  function removeStep(idx) {
    seqSteps = seqSteps.filter((_, i) => i !== idx);
  }

  function moveStep(idx, dir) {
    const nextIdx = idx + dir;
    if (nextIdx < 0 || nextIdx >= seqSteps.length) return;
    const copy = [...seqSteps];
    [copy[idx], copy[nextIdx]] = [copy[nextIdx], copy[idx]];
    seqSteps = copy;
  }

  function editSequence(seq) {
    editingSeqId = seq.id;
    seqName = seq.name;
    seqSteps = (seq.steps || []).map(apiToStep);
    if (seqSteps.length === 0) seqSteps = [makeEmptyStep()];
  }

  function resetSeqBuilder() {
    editingSeqId = '';
    seqName = '';
    seqSteps = [makeEmptyStep()];
    seqSteps[0].delay_before_ms = 0;
  }

  async function saveSequence(e) {
    e.preventDefault();
    const name = seqName.trim() || `Sequence ${sequences.length + 1}`;
    const id = editingSeqId || 'seq-' + Date.now();
    const built = { id, name, steps: seqSteps.map(stepToApi) };
    const next = editingSeqId
      ? sequences.map((s) => (s.id === editingSeqId ? built : s))
      : [...sequences, built];
    saving = true;
    try {
      await api('/api/v1/sequences', { method: 'POST', body: JSON.stringify(next) });
      sequences = next;
      if (!actionSequenceId) actionSequenceId = id;
      onToast(editingSeqId ? `Updated sequence "${name}"` : `Saved sequence "${name}"`);
      resetSeqBuilder();
    } catch (err) {
      onToast('Error saving sequence: ' + err.message);
    } finally {
      saving = false;
    }
  }

  async function deleteSequence(id) {
    const next = sequences.filter((s) => s.id !== id);
    saving = true;
    try {
      await api('/api/v1/sequences', { method: 'POST', body: JSON.stringify(next) });
      sequences = next;
      if (editingSeqId === id) resetSeqBuilder();
      onToast('Sequence deleted');
    } catch (err) {
      onToast('Error: ' + err.message);
    } finally {
      saving = false;
    }
  }

  async function runSequenceNow(seq) {
    try {
      const res = await api(`/api/v1/sequences/${encodeURIComponent(seq.id)}/run`, { method: 'POST' });
      onToast(`Running "${seq.name}" (${res.steps} enabled step${res.steps === 1 ? '' : 's'})`);
    } catch (err) {
      onToast('Run error: ' + err.message);
    }
  }

  // ---- Trigger Rules helpers ----
  async function persistRules(nextRules, msg) {
    saving = true;
    try {
      await api('/api/v1/triggers', {
        method: 'POST',
        body: JSON.stringify(nextRules),
      });
      rules = nextRules;
      onToast(msg);
    } catch (err) {
      onToast('Error saving triggers: ' + err.message);
    } finally {
      saving = false;
    }
  }

  function buildEvent() {
    if (eventType === 'dhcp_lease_granted') return { type: 'dhcp_lease_granted', interface: eventInterface.trim() };
    if (eventType === 'gpio_triggered') return { type: 'gpio_triggered', pin: Number(eventPin) };
    return { type: eventType };
  }

  function buildAction() {
    if (actionType === 'run_ducky_script') return { type: 'run_ducky_script', script: actionScript.trim(), layout: actionLayout };
    if (actionType === 'run_sequence') return { type: 'run_sequence', id: actionSequenceId };
    if (actionType === 'run_shell_script') return { type: 'run_shell_script', command: actionCommand.trim() };
    if (actionType === 'deploy_template') return { type: 'deploy_template', name: actionTemplate.trim() };
    if (actionType === 'led_blink') return { type: 'led_blink', count: Number(actionBlinkCount) };
    return { type: 'log_message', message: actionLogMsg.trim() };
  }

  async function addRule(e) {
    e.preventDefault();
    if (actionType === 'run_sequence' && !actionSequenceId) {
      onToast('Create an Action Sequence first before wiring a trigger to it.');
      return;
    }
    const id = 'rule-' + Date.now();
    const name = ruleName.trim() || `${eventType} → ${actionType}`;
    const next = [
      ...rules,
      {
        id,
        name,
        enabled: true,
        one_shot: oneShot,
        trigger: buildEvent(),
        action: buildAction(),
      },
    ];
    await persistRules(next, `Added trigger "${name}"`);
    ruleName = '';
  }

  async function toggleRule(id) {
    const next = rules.map((r) => (r.id === id ? { ...r, enabled: !r.enabled } : r));
    await persistRules(next, 'Trigger updated');
  }

  async function deleteRule(id) {
    const next = rules.filter((r) => r.id !== id);
    await persistRules(next, 'Trigger deleted');
  }

  async function testRule(rule) {
    try {
      const res = await api('/api/v1/triggers/test', {
        method: 'POST',
        body: JSON.stringify(rule.trigger),
      });
      onToast(`Fired "${rule.name}" (${res.actions_triggered} action(s))`);
    } catch (err) {
      onToast('Error: ' + err.message);
    }
  }

  function describeEvent(ev) {
    switch (ev?.type) {
      case 'service_started': return 'On Boot (Service Started)';
      case 'usb_connected': return 'USB Connected';
      case 'usb_disconnected': return 'USB Disconnected';
      case 'dhcp_lease_granted': return `DHCP Lease (${ev.interface || 'any'})`;
      case 'wifi_ap_started': return 'WiFi AP Started';
      case 'wifi_sta_connected': return 'WiFi STA Connected';
      case 'gpio_triggered': return `GPIO Pin ${ev.pin} Pressed`;
      default: return ev?.type || 'unknown';
    }
  }

  function describeAction(act) {
    switch (act?.type) {
      case 'run_ducky_script': return `Run DuckyScript "${act.script}" (${act.layout})`;
      case 'run_sequence': {
        const s = sequences.find((x) => x.id === act.id);
        return `Run Sequence "${s ? s.name : act.id}"`;
      }
      case 'run_shell_script': return `Shell: ${act.command}`;
      case 'deploy_template': return `Deploy Template "${act.name}"`;
      case 'led_blink': return `Blink ACT LED ×${act.count}`;
      case 'log_message': return `Log: ${act.message}`;
      default: return act?.type || 'unknown';
    }
  }
</script>

<div class="page-head">
  <h2>Triggers &amp; Action Sequences</h2>
  <p class="muted">
    Chain multiple DuckyScripts and actions with custom delays in between (run manually or automatically), and wire hardware/network events to fire them.
  </p>
</div>

<!-- 1. Action Sequences (Multi-Step Chains) -->
<div class="card">
  <div class="row between" style="margin-bottom:.75rem">
    <div>
      <h3 style="margin:0">Action Sequences ({sequences.length})</h3>
      <p class="muted" style="font-size:.82rem;margin:.2rem 0 0">
        Run multiple scripts and actions one after another with custom delays. Each DuckyScript finishes before the next step begins.
      </p>
    </div>
    <button type="button" class="btn ghost sm" onclick={loadAll} disabled={loading}>
      {loading ? 'Loading...' : 'Refresh'}
    </button>
  </div>

  {#if sequences.length > 0}
    <div class="ums-list" style="margin-bottom:1rem">
      {#each sequences as seq}
        <div class={{ 'ums-row': true, selected: editingSeqId === seq.id }}>
          <div style="flex:1">
            <div class="row" style="gap:.45rem">
              <strong>{seq.name}</strong>
              <span class="ep-pill">{(seq.steps || []).filter((s) => s.enabled).length} / {(seq.steps || []).length} steps</span>
            </div>
            <div class="muted" style="font-size:.8rem;margin-top:.25rem">
              {#each seq.steps || [] as st, i}
                {#if i > 0} → {/if}
                <span style={st.enabled ? '' : 'text-decoration:line-through;opacity:.55'}>
                  {#if st.delay_before_ms > 0}[+{st.delay_before_ms}ms] {/if}{describeAction(st.action)}
                </span>
              {/each}
            </div>
          </div>
          <div class="row" style="gap:.35rem">
            <button type="button" class="btn primary sm" onclick={() => runSequenceNow(seq)}>
              &#9654; Run Now
            </button>
            <button type="button" class="btn ghost sm" onclick={() => editSequence(seq)}>
              Edit
            </button>
            <button type="button" class="btn ghost sm" disabled={saving} onclick={() => deleteSequence(seq.id)}>
              Delete
            </button>
          </div>
        </div>
      {/each}
    </div>
  {/if}

  <form class="ums-box" style="margin-top:0" onsubmit={saveSequence}>
    <div class="row between" style="margin-bottom:.7rem">
      <strong style="font-size:.9rem">
        {editingSeqId ? `Edit Sequence: ${seqName}` : 'Build New Action Sequence'}
      </strong>
      {#if editingSeqId}
        <button type="button" class="btn ghost sm" onclick={resetSeqBuilder}>Cancel Edit</button>
      {/if}
    </div>

    <label style="margin-bottom:.75rem">
      Sequence Name
      <input bind:value={seqName} placeholder="e.g. Full Windows Demo Chain" />
    </label>

    <div class="ums-list">
      {#each seqSteps as step, idx}
        <div class="ums-row" style="flex-direction:column;align-items:stretch;gap:.5rem;padding:.65rem">
          <div class="row between">
            <label class="check" style="margin:0">
              <input type="checkbox" bind:checked={step.enabled} />
              <strong>Step {idx + 1}</strong>
            </label>
            <div class="row" style="gap:.3rem">
              <button type="button" class="btn ghost sm" disabled={idx === 0} onclick={() => moveStep(idx, -1)}>↑</button>
              <button type="button" class="btn ghost sm" disabled={idx === seqSteps.length - 1} onclick={() => moveStep(idx, 1)}>↓</button>
              <button type="button" class="btn danger sm" disabled={seqSteps.length <= 1} onclick={() => removeStep(idx)}>×</button>
            </div>
          </div>

          <div class="form-grid">
            <label>
              Delay before step (ms)
              <input type="number" min="0" step="100" bind:value={step.delay_before_ms} />
            </label>

            <label>
              Action
              <select bind:value={step.actionType}>
                <option value="run_ducky_script">Run DuckyScript</option>
                <option value="led_blink">Blink ACT LED</option>
                <option value="run_shell_script">Run Shell Command</option>
                <option value="deploy_template">Deploy Template</option>
                <option value="log_message">Log Message</option>
              </select>
            </label>

            {#if step.actionType === 'run_ducky_script'}
              {#if savedScripts.length > 0}
                <label>
                  Saved Script
                  <select bind:value={step.script}>
                    {#each savedScripts as s}
                      <option value={s}>{s}</option>
                    {/each}
                  </select>
                </label>
              {/if}
              <label>
                Script Path / Inline
                <input class="mono" bind:value={step.script} placeholder="Windows/Prank/ASCIIRickRoll.txt" />
              </label>
              <label>
                Layout
                <select bind:value={step.layout}>
                  {#each layouts as l}
                    <option value={l}>{l.toUpperCase()}</option>
                  {/each}
                </select>
              </label>
            {:else if step.actionType === 'led_blink'}
              <label>
                Blink count
                <input type="number" min="1" max="20" bind:value={step.count} />
              </label>
            {:else if step.actionType === 'run_shell_script'}
              <label>
                Shell Command
                <input class="mono" bind:value={step.command} placeholder="echo step >> /tmp/seq.log" />
              </label>
            {:else if step.actionType === 'deploy_template'}
              <label>
                Template Name
                <input class="mono" bind:value={step.template} placeholder="startup" />
              </label>
            {:else}
              <label>
                Log Message
                <input bind:value={step.message} />
              </label>
            {/if}
          </div>
        </div>
      {/each}
    </div>

    <div class="row" style="margin-top:.75rem;gap:.5rem">
      <button type="button" class="btn ghost sm" onclick={addStep}>+ Add Step</button>
      <button type="submit" class="btn primary sm" disabled={saving}>
        {saving ? 'Saving...' : editingSeqId ? 'Update Sequence' : 'Save Sequence'}
      </button>
    </div>
  </form>
</div>

<!-- 2. Active Trigger Rules -->
<div class="card">
  <div class="row between" style="margin-bottom:.75rem">
    <h3 style="margin:0">Active Trigger Rules ({rules.length})</h3>
    <button type="button" class="btn ghost sm" onclick={loadAll} disabled={loading}>
      {loading ? 'Loading...' : 'Refresh'}
    </button>
  </div>

  {#if rules.length === 0}
    <p class="muted" style="margin:0">No trigger rules configured yet. Add one below to run a script or sequence automatically.</p>
  {:else}
    <div class="ums-list">
      {#each rules as rule}
        <div class={{ 'ums-row': true, selected: rule.enabled }}>
          <div style="flex:1">
            <div class="row" style="gap:.45rem">
              <strong>{rule.name}</strong>
              {#if rule.one_shot}<span class="ep-pill">one-shot</span>{/if}
              {#if !rule.enabled}<span class="ep-pill">disabled</span>{/if}
            </div>
            <div class="muted" style="font-size:.82rem;margin-top:.2rem">
              When <strong>{describeEvent(rule.trigger)}</strong> → {describeAction(rule.action)}
            </div>
          </div>
          <div class="row" style="gap:.35rem">
            <button type="button" class="btn ghost sm" disabled={saving} onclick={() => toggleRule(rule.id)}>
              {rule.enabled ? 'Disable' : 'Enable'}
            </button>
            <button type="button" class="btn primary sm" onclick={() => testRule(rule)}>
              Test
            </button>
            <button type="button" class="btn ghost sm" disabled={saving} onclick={() => deleteRule(rule.id)}>
              Delete
            </button>
          </div>
        </div>
      {/each}
    </div>
  {/if}
</div>

<!-- 3. Add Trigger Rule -->
<form class="card" onsubmit={addRule}>
  <h3 style="margin:0 0 .85rem">Add Automatic Trigger Rule</h3>

  <label style="margin-bottom:.9rem">
    Rule Name
    <input bind:value={ruleName} placeholder="e.g. Auto-run Demo Chain on USB plug-in" />
  </label>

  <div class="usb-grid-2">
    <div class="ums-box" style="margin-top:0">
      <div class="muted" style="font-size:.75rem;text-transform:uppercase;letter-spacing:.06em;margin-bottom:.55rem">
        1 · When (Trigger Event)
      </div>
      <div class="id-col">
        <label>
          Event
          <select bind:value={eventType}>
            <option value="usb_connected">USB Connected to Host</option>
            <option value="usb_disconnected">USB Disconnected</option>
            <option value="dhcp_lease_granted">DHCP Lease Granted</option>
            <option value="service_started">On Boot (Service Started)</option>
            <option value="wifi_ap_started">WiFi AP Started</option>
            <option value="gpio_triggered">GPIO Pin Pressed (Falling Edge)</option>
          </select>
        </label>

        {#if eventType === 'dhcp_lease_granted'}
          <label>
            Interface (blank = any)
            <input bind:value={eventInterface} placeholder="usbeth" />
          </label>
        {:else if eventType === 'gpio_triggered'}
          <label>
            BCM GPIO Pin (2–27, enable in System → GPIO)
            <input type="number" min="2" max="27" bind:value={eventPin} />
          </label>
        {/if}

        <label class="check" style="margin-top:.25rem">
          <input type="checkbox" bind:checked={oneShot} />
          One-shot (fire only once per boot)
        </label>
      </div>
    </div>

    <div class="ums-box" style="margin-top:0">
      <div class="muted" style="font-size:.75rem;text-transform:uppercase;letter-spacing:.06em;margin-bottom:.55rem">
        2 · Then (Action)
      </div>
      <div class="id-col">
        <label>
          Action
          <select bind:value={actionType}>
            <option value="run_sequence">Run Action Sequence (Multi-Step Chain)</option>
            <option value="run_ducky_script">Run Single DuckyScript</option>
            <option value="led_blink">Blink Onboard ACT LED</option>
            <option value="deploy_template">Deploy Saved Template</option>
            <option value="run_shell_script">Run Shell Command</option>
            <option value="log_message">Log Message</option>
          </select>
        </label>

        {#if actionType === 'run_sequence'}
          {#if sequences.length > 0}
            <label>
              Select Sequence
              <select bind:value={actionSequenceId}>
                {#each sequences as seq}
                  <option value={seq.id}>{seq.name}</option>
                {/each}
              </select>
            </label>
          {:else}
            <div class="muted" style="font-size:.82rem">
              Create an Action Sequence above first, then pick it here.
            </div>
          {/if}
        {:else if actionType === 'run_ducky_script'}
          {#if savedScripts.length > 0}
            <label>
              Pick Saved Script
              <select bind:value={actionScript}>
                {#each savedScripts as s}
                  <option value={s}>{s}</option>
                {/each}
              </select>
            </label>
          {/if}
          <label>
            Script Path or Inline DuckyScript
            <input class="mono" bind:value={actionScript} placeholder="Windows/Prank/ASCIIRickRoll.txt" />
          </label>
          <label>
            Keyboard Layout
            <select bind:value={actionLayout}>
              {#each layouts as l}
                <option value={l}>{l.toUpperCase()}</option>
              {/each}
            </select>
          </label>
        {:else if actionType === 'led_blink'}
          <label>
            Blink count (1–20)
            <input type="number" min="1" max="20" bind:value={actionBlinkCount} />
          </label>
        {:else if actionType === 'deploy_template'}
          <label>
            Template Name
            <input class="mono" bind:value={actionTemplate} placeholder="startup" />
          </label>
        {:else if actionType === 'run_shell_script'}
          <label>
            Shell Command
            <input class="mono" bind:value={actionCommand} placeholder="echo triggered >> /tmp/test.log" />
          </label>
        {:else}
          <label>
            Log Message
            <input bind:value={actionLogMsg} />
          </label>
        {/if}
      </div>
    </div>
  </div>

  <div class="row" style="margin-top:1rem;padding-top:.85rem;border-top:1px solid var(--border)">
    <button type="submit" class="btn primary" disabled={saving}>
      {saving ? 'Saving...' : '+ Add & Save Rule'}
    </button>
  </div>
</form>
