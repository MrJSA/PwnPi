<script>
  import { api } from '../lib/api.js';

  let { layouts = ['us'], onToast } = $props();

  let rules = $state([]);
  let loading = $state(false);
  let saving = $state(false);
  let savedScripts = $state([]);

  function flattenScripts(nodes, out = []) {
    for (const n of nodes || []) {
      if (n.is_dir) flattenScripts(n.children, out);
      else out.push(n.path);
    }
    return out;
  }

  async function loadScripts() {
    try {
      const tree = await api('/api/v1/payloads');
      savedScripts = flattenScripts(tree);
      if (savedScripts.length && !actionScript) {
        actionScript = savedScripts[0];
      }
    } catch {}
  }

  // New rule builder state
  let ruleName = $state('');
  let eventType = $state('usb_connected');
  let eventInterface = $state('usbeth');
  let eventPin = $state(17);
  let actionType = $state('run_ducky_script');
  let actionScript = $state('Windows/Prank/ASCIIRickRoll.txt');
  let actionLayout = $state('de');
  let actionCommand = $state('');
  let actionTemplate = $state('startup');
  let actionBlinkCount = $state(3);
  let actionLogMsg = $state('Trigger fired!');
  let oneShot = $state(false);

  async function loadRules() {
    loading = true;
    try {
      rules = await api('/api/v1/triggers');
    } catch (err) {
      onToast('Error loading triggers: ' + err.message);
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    loadRules();
    loadScripts();
  });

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
    if (actionType === 'run_shell_script') return { type: 'run_shell_script', command: actionCommand.trim() };
    if (actionType === 'deploy_template') return { type: 'deploy_template', name: actionTemplate.trim() };
    if (actionType === 'led_blink') return { type: 'led_blink', count: Number(actionBlinkCount) };
    return { type: 'log_message', message: actionLogMsg.trim() };
  }

  async function addRule(e) {
    e.preventDefault();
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
      case 'run_shell_script': return `Shell: ${act.command}`;
      case 'deploy_template': return `Deploy Template "${act.name}"`;
      case 'led_blink': return `Blink ACT LED ×${act.count}`;
      case 'log_message': return `Log: ${act.message}`;
      default: return act?.type || 'unknown';
    }
  }
</script>

<div class="page-head">
  <h2>Triggers &amp; Actions</h2>
  <p class="muted">
    Automate payloads, templates, LED blinks, or shell commands when USB connects, a DHCP lease is granted, or a GPIO button is pressed. Rules are saved to startup.
  </p>
</div>

<div class="card">
  <div class="row between" style="margin-bottom:.75rem">
    <h3 style="margin:0">Active Rules ({rules.length})</h3>
    <button type="button" class="btn ghost sm" onclick={loadRules} disabled={loading}>
      {loading ? 'Loading...' : 'Refresh'}
    </button>
  </div>

  {#if rules.length === 0}
    <p class="muted">No trigger rules configured yet. Add one below.</p>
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

<form class="card" onsubmit={addRule}>
  <h3 style="margin:0 0 .85rem">Add Trigger Rule</h3>

  <label style="margin-bottom:.9rem">
    Rule Name
    <input bind:value={ruleName} placeholder="e.g. Auto-run RickRoll on USB plug-in" />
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
            <option value="run_ducky_script">Run DuckyScript</option>
            <option value="led_blink">Blink Onboard ACT LED</option>
            <option value="deploy_template">Deploy Saved Template</option>
            <option value="run_shell_script">Run Shell Command</option>
            <option value="log_message">Log Message</option>
          </select>
        </label>

        {#if actionType === 'run_ducky_script'}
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
