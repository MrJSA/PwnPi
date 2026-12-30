<script>
  import { api } from '../lib/api.js';

  let { bootProfile = 'startup', onDeployed, onToast } = $props();

  let templates = $state([]);
  let loading = $state(false);
  let newName = $state('');
  let saving = $state(false);
  let busyName = $state('');
  let inspectedName = $state('');
  let inspectedJson = $state('');

  async function loadList() {
    loading = true;
    try {
      templates = await api('/api/v1/templates');
    } catch (err) {
      onToast('Error loading templates: ' + err.message);
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    loadList();
  });

  async function saveSnapshot(e) {
    e.preventDefault();
    const clean = newName.trim().replace(/[^a-zA-Z0-9_-]/g, '-');
    if (!clean) {
      onToast('Enter a profile name (letters, numbers, - or _)');
      return;
    }
    saving = true;
    try {
      await api('/api/v1/templates/snapshot', {
        method: 'POST',
        body: JSON.stringify({ name: clean }),
      });
      newName = '';
      onToast(`Saved current setup as "${clean}"`);
      await loadList();
    } catch (err) {
      onToast('Error: ' + err.message);
    } finally {
      saving = false;
    }
  }

  async function deployProfile(name) {
    if (!confirm(`Deploy profile "${name}"?\n\nThis applies its USB, WiFi, Bluetooth, Network, and Trigger settings.`)) return;
    busyName = name;
    const onUsbLink = window.location.hostname === '172.16.0.1';
    try {
      await api(`/api/v1/templates/${encodeURIComponent(name)}/deploy`, { method: 'POST' });
      onToast(`Deployed profile "${name}"`);
      await onDeployed();
    } catch (err) {
      const isNetDrop =
        err instanceof TypeError || /failed to fetch|networkerror|load failed/i.test(err?.message || '');
      if (onUsbLink && isNetDrop) {
        onToast(`Deploying "${name}" — reconnecting...`);
        for (let i = 0; i < 12; i++) {
          await new Promise((r) => setTimeout(r, 1000));
          try {
            await api('/api/v1/status');
            await onDeployed();
            onToast(`Deployed profile "${name}"`);
            busyName = '';
            return;
          } catch {}
        }
        onToast('Profile deployed — refresh once 172.16.0.1 reconnects');
      } else {
        onToast('Error: ' + err.message);
      }
    } finally {
      busyName = '';
    }
  }

  async function setStartup(name) {
    if (!confirm(`Make "${name}" the boot-time startup profile?`)) return;
    busyName = name;
    try {
      await api(`/api/v1/templates/${encodeURIComponent(name)}/startup`, { method: 'POST' });
      onToast(`"${name}" is now the boot startup profile`);
      await onDeployed();
      await loadList();
    } catch (err) {
      onToast('Error: ' + err.message);
    } finally {
      busyName = '';
    }
  }

  async function toggleInspect(name) {
    if (inspectedName === name) {
      inspectedName = '';
      inspectedJson = '';
      return;
    }
    try {
      const data = await api(`/api/v1/templates/${encodeURIComponent(name)}`);
      inspectedName = name;
      inspectedJson = JSON.stringify(data, null, 2);
    } catch (err) {
      onToast('Error: ' + err.message);
    }
  }

  async function overwriteProfile(name) {
    if (!confirm(`Overwrite profile "${name}" with your current live USB, WiFi, Bluetooth, Network, and Trigger settings?`)) return;
    busyName = name;
    try {
      await api('/api/v1/templates/snapshot', {
        method: 'POST',
        body: JSON.stringify({ name }),
      });
      if (name === bootProfile && name !== 'startup') {
        await api(`/api/v1/templates/${encodeURIComponent(name)}/startup`, { method: 'POST' });
      }
      if (inspectedName === name) {
        const data = await api(`/api/v1/templates/${encodeURIComponent(name)}`);
        inspectedJson = JSON.stringify(data, null, 2);
      }
      onToast(`Overwrote profile "${name}" with current settings`);
      await loadList();
    } catch (err) {
      onToast('Error: ' + err.message);
    } finally {
      busyName = '';
    }
  }

  async function removeProfile(name) {
    if (!confirm(`Delete profile "${name}"?`)) return;
    busyName = name;
    try {
      await api(`/api/v1/templates/${encodeURIComponent(name)}`, { method: 'DELETE' });
      if (inspectedName === name) {
        inspectedName = '';
        inspectedJson = '';
      }
      onToast(`Deleted profile "${name}"`);
      await loadList();
    } catch (err) {
      onToast('Error: ' + err.message);
    } finally {
      busyName = '';
    }
  }
</script>

<div class="page-head">
  <h2>Templates &amp; Profiles</h2>
  <p class="muted">
    Snapshot your active USB, WiFi, Bluetooth, Network, and Trigger configuration into reusable profiles and choose which one loads at boot.
  </p>
</div>

<form class="card" onsubmit={saveSnapshot}>
  <h3 style="margin-top:0">Save Current Setup</h3>
  <div class="row" style="gap:.5rem;align-items:flex-end">
    <label style="flex:1;margin:0">
      Profile name
      <input bind:value={newName} placeholder="e.g. stealth-hid, drive-2gb, wifi-ap" />
    </label>
    <button type="submit" class="btn primary" style="height:38px" disabled={saving}>
      {saving ? 'Saving...' : '+ Save Snapshot'}
    </button>
  </div>
</form>

<div class="card">
  <div class="row between" style="margin-bottom:.75rem">
    <h3 style="margin:0">Saved Profiles</h3>
    <button type="button" class="btn ghost sm" onclick={loadList} disabled={loading}>
      {loading ? 'Loading...' : 'Refresh'}
    </button>
  </div>

  {#if templates.length === 0}
    <p class="muted">No saved templates found.</p>
  {:else}
    <div class="ums-list">
      {#each templates as name}
        <div class={{ 'ums-row': true, selected: name === bootProfile }}>
          <div class="row" style="gap:.5rem">
            <strong class="mono">{name}</strong>
            {#if name === bootProfile}
              <span class="badge-live">Boot Default</span>
            {/if}
          </div>
          <div class="row" style="gap:.35rem">
            <button type="button" class="btn primary sm" disabled={busyName === name} onclick={() => deployProfile(name)}>
              {busyName === name ? '...' : 'Deploy'}
            </button>
            <button type="button" class="btn ghost sm" disabled={busyName === name} onclick={() => overwriteProfile(name)}>
              Overwrite
            </button>
            {#if name !== bootProfile}
              <button type="button" class="btn ghost sm" disabled={busyName === name} onclick={() => setStartup(name)}>
                Set as Boot
              </button>
            {/if}
            <button type="button" class="btn ghost sm" onclick={() => toggleInspect(name)}>
              {inspectedName === name ? 'Hide' : 'Inspect'}
            </button>
            <button
              type="button"
              class="btn ghost sm"
              disabled={name === 'startup' || busyName === name}
              onclick={() => removeProfile(name)}
            >
              Delete
            </button>
          </div>
        </div>
      {/each}
    </div>
  {/if}

  {#if inspectedName}
    <div style="margin-top:.85rem">
      <div class="muted" style="font-size:.82rem;margin-bottom:.35rem">
        JSON for <strong class="mono">{inspectedName}</strong>:
      </div>
      <pre class="code">{inspectedJson}</pre>
    </div>
  {/if}
</div>
