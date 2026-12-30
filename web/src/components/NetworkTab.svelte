<script>
  import { api } from '../lib/api.js';

  const IFACE_META = {
    usbeth: { label: 'usbeth', desc: 'USB Ethernet Bridge (RNDIS + CDC ECM)' },
    wlan0: { label: 'wlan0', desc: 'WiFi Access Point / Station' },
    bteth: { label: 'bteth', desc: 'Bluetooth NAP Bridge' },
  };

  let { status = null, onDeployed, onToast } = $props();

  let selectedName = $state('usbeth');
  let saving = $state(false);
  let dirty = $state(false);

  let draft = $state({
    name: 'usbeth',
    mode: 'dhcp_server',
    ip_cidr: '172.16.0.1/29',
    dhcp: {
      range_start: '172.16.0.2',
      range_end: '172.16.0.6',
      lease_time: '5m',
      gateway: '',
      dns: '',
    },
  });

  let interfaces = $derived(status?.networks || []);
  let leases = $derived(status?.leases || []);

  function loadDraft(name) {
    const found = interfaces.find((n) => n.name === name);
    if (!found) return;
    draft = {
      name: found.name,
      mode: found.mode || 'dhcp_server',
      ip_cidr: found.ip_cidr || '',
      dhcp: {
        range_start: found.dhcp?.range_start || '',
        range_end: found.dhcp?.range_end || '',
        lease_time: found.dhcp?.lease_time || '15m',
        gateway: found.dhcp?.gateway || '',
        dns: found.dhcp?.dns || '',
      },
    };
    dirty = false;
  }

  $effect(() => {
    if (!dirty && interfaces.length) {
      const exists = interfaces.some((n) => n.name === selectedName);
      const target = exists ? selectedName : interfaces[0].name;
      selectedName = target;
      loadDraft(target);
    }
  });

  function selectInterface(name) {
    selectedName = name;
    loadDraft(name);
  }

  function formatExpiry(raw) {
    const n = Number(raw);
    if (!Number.isNaN(n) && n > 1000000000) {
      return new Date(n * 1000).toLocaleTimeString();
    }
    return raw || '—';
  }

  async function saveInterface(e) {
    e.preventDefault();
    const onSameLink =
      (draft.name === 'usbeth' && window.location.hostname === '172.16.0.1') ||
      (draft.name === 'wlan0' && window.location.hostname === '172.24.0.1') ||
      (draft.name === 'bteth' && window.location.hostname === '172.26.0.1');

    if (onSameLink) {
      const ok = confirm(
        `You are currently connected via ${draft.name} (${window.location.hostname}). Changing its IP or disabling it may disconnect this browser session. Continue?`
      );
      if (!ok) return;
    }

    saving = true;
    try {
      const payload = {
        name: draft.name,
        mode: draft.mode,
        ip_cidr: draft.ip_cidr.trim(),
        dhcp: {
          range_start: draft.dhcp.range_start.trim(),
          range_end: draft.dhcp.range_end.trim(),
          lease_time: draft.dhcp.lease_time.trim() || '15m',
          gateway: draft.dhcp.gateway.trim() || null,
          dns: draft.dhcp.dns.trim() || null,
        },
      };
      await api('/api/v1/network', {
        method: 'POST',
        body: JSON.stringify(payload),
      });
      dirty = false;
      onToast(`Saved & deployed ${draft.name}`);
      await onDeployed();
    } catch (err) {
      onToast('Error: ' + err.message);
    } finally {
      saving = false;
    }
  }
</script>

<div class="page-head">
  <h2>Network &amp; DHCP Leases</h2>
  <p class="muted">
    Inspect clients connected to PwnPi's DHCP servers and configure IP / DHCP settings for USB Ethernet, WiFi, and Bluetooth.
  </p>
</div>

<!-- Active DHCP Leases Table -->
<div class="card">
  <div class="row between" style="margin-bottom:.75rem">
    <h3 style="margin:0">Active DHCP Leases ({leases.length})</h3>
    <button type="button" class="btn ghost sm" onclick={onDeployed}>Refresh</button>
  </div>

  {#if leases.length === 0}
    <p class="muted" style="margin:0;font-size:.88rem">No active DHCP leases right now.</p>
  {:else}
    <div class="table-wrap">
      <table class="net-table">
        <thead>
          <tr>
            <th>Interface</th>
            <th>IP Address</th>
            <th>Hostname</th>
            <th>MAC Address</th>
            <th>Expires</th>
          </tr>
        </thead>
        <tbody>
          {#each leases as l}
            <tr>
              <td><span class="ep-pill">{l.interface}</span></td>
              <td class="mono">{l.ip}</td>
              <td>{l.hostname && l.hostname !== '*' ? l.hostname : '—'}</td>
              <td class="mono muted">{l.mac}</td>
              <td class="muted">{formatExpiry(l.expires)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</div>

<!-- Interface Configuration Editor -->
<form class="card" onsubmit={saveInterface}>
  <div class="row between" style="margin-bottom:.85rem">
    <h3 style="margin:0">Interface Configuration</h3>
    <div class="row" style="gap:.4rem">
      {#each interfaces as iface}
        <button
          type="button"
          class={{ btn: true, sm: true, primary: selectedName === iface.name, ghost: selectedName !== iface.name }}
          onclick={() => selectInterface(iface.name)}
        >
          {iface.name}
        </button>
      {/each}
    </div>
  </div>

  <p class="muted" style="font-size:.84rem;margin:0 0 .85rem">
    <strong class="mono">{draft.name}</strong>
    {#if IFACE_META[draft.name]}
      — {IFACE_META[draft.name].desc}
    {/if}
  </p>

  <div class="form-grid">
    <label>
      Mode
      <select bind:value={draft.mode} onchange={() => { dirty = true; }}>
        <option value="dhcp_server">DHCP Server (Static IP + dnsmasq)</option>
        <option value="static">Static IP Only</option>
        <option value="dhcp_client">DHCP Client (dhcpcd)</option>
        <option value="disabled">Disabled</option>
      </select>
    </label>

    <label>
      IP Address / CIDR
      <input
        class="mono"
        bind:value={draft.ip_cidr}
        disabled={draft.mode === 'dhcp_client' || draft.mode === 'disabled'}
        oninput={() => { dirty = true; }}
        placeholder="172.16.0.1/29"
      />
    </label>
  </div>

  {#if draft.mode === 'dhcp_server'}
    <div class="ums-box" style="margin-top:.9rem">
      <div class="muted" style="font-size:.76rem;text-transform:uppercase;letter-spacing:.06em;margin-bottom:.6rem">
        DHCP Server Pool (dnsmasq)
      </div>
      <div class="form-grid">
        <label>
          Range Start
          <input class="mono" bind:value={draft.dhcp.range_start} oninput={() => { dirty = true; }} placeholder="172.16.0.2" />
        </label>
        <label>
          Range End
          <input class="mono" bind:value={draft.dhcp.range_end} oninput={() => { dirty = true; }} placeholder="172.16.0.6" />
        </label>
        <label>
          Lease Time
          <input class="mono" bind:value={draft.dhcp.lease_time} oninput={() => { dirty = true; }} placeholder="5m" />
        </label>
        <label>
          Gateway (optional)
          <input class="mono" bind:value={draft.dhcp.gateway} oninput={() => { dirty = true; }} placeholder="blank = none" />
        </label>
        <label>
          DNS Server (optional)
          <input class="mono" bind:value={draft.dhcp.dns} oninput={() => { dirty = true; }} placeholder="blank = none" />
        </label>
      </div>
    </div>
  {/if}

  <div class="row" style="margin-top:1rem;padding-top:.85rem;border-top:1px solid var(--border)">
    <button type="submit" class="btn primary" disabled={saving}>
      {saving ? 'Deploying...' : `Save & Deploy ${draft.name}`}
    </button>
    <button type="button" class="btn ghost" disabled={!dirty || saving} onclick={() => loadDraft(selectedName)}>
      Discard changes
    </button>
  </div>
</form>
