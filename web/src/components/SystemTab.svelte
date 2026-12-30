<script>
  import { api, getToken } from '../lib/api.js';

  let { status = null, onRefresh, onToast } = $props();

  let gpioInput = $state('');
  let curPw = $state('');
  let newPw = $state('');
  let confirmPw = $state('');

  // Live Log Viewer state
  let logSource = $state('pwnpi');
  let logLines = $state(200);
  let logContent = $state('');
  let logLoading = $state(false);
  let autoRefreshLogs = $state(false);

  // Backup / Restore state
  let backupBusy = $state(false);
  let restoreBusy = $state(false);
  let restoreInputEl = $state(null);

  // HTTPS state
  let httpsBusy = $state(false);

  $effect(() => {
    if (Array.isArray(status?.gpio_pins)) {
      gpioInput = status.gpio_pins.join(', ');
    }
  });

  async function loadLogs() {
    logLoading = true;
    try {
      const res = await api(`/api/v1/system/logs?source=${encodeURIComponent(logSource)}&lines=${Number(logLines)}`);
      logContent = res.content || '(empty)';
    } catch (err) {
      logContent = 'Error loading logs: ' + err.message;
    } finally {
      logLoading = false;
    }
  }

  $effect(() => {
    // Re-load when source or line count changes
    logSource;
    logLines;
    loadLogs();
  });

  $effect(() => {
    if (!autoRefreshLogs) return;
    const id = setInterval(loadLogs, 3000);
    return () => clearInterval(id);
  });

  async function downloadBackup() {
    backupBusy = true;
    try {
      const res = await fetch('/api/v1/system/backup', {
        headers: { Authorization: 'Bearer ' + getToken() },
      });
      if (!res.ok) {
        const err = await res.json().catch(() => ({ error: res.statusText }));
        throw new Error(err.error || res.statusText);
      }
      const blob = await res.blob();
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = `pwnpi-backup-${new Date().toISOString().slice(0, 10)}.tar.gz`;
      a.click();
      URL.revokeObjectURL(url);
      onToast('Backup downloaded');
    } catch (err) {
      onToast('Backup error: ' + err.message);
    } finally {
      backupBusy = false;
    }
  }

  async function handleRestoreFile(e) {
    const file = e.currentTarget.files?.[0];
    e.currentTarget.value = '';
    if (!file) return;
    if (!confirm(`Restore templates and payloads from "${file.name}"? Existing files with the same names will be overwritten.`)) {
      return;
    }
    restoreBusy = true;
    try {
      const res = await fetch('/api/v1/system/restore', {
        method: 'POST',
        headers: {
          Authorization: 'Bearer ' + getToken(),
          'Content-Type': 'application/gzip',
        },
        body: file,
      });
      const data = await res.json().catch(() => ({}));
      if (!res.ok) throw new Error(data.error || res.statusText);
      onToast(`Restored ${data.entries} entries from backup`);
      await onRefresh();
    } catch (err) {
      onToast('Restore error: ' + err.message);
    } finally {
      restoreBusy = false;
    }
  }

  async function setHttps(enabled, regenerate = false) {
    httpsBusy = true;
    try {
      await api('/api/v1/system/https', {
        method: 'POST',
        body: JSON.stringify({ enabled, regenerate }),
      });
      onToast(
        enabled
          ? regenerate
            ? 'Regenerated TLS cert and restarted HTTPS on :8443'
            : 'HTTPS enabled on port 8443'
          : 'HTTPS disabled'
      );
      await onRefresh();
    } catch (err) {
      onToast('HTTPS error: ' + err.message);
    } finally {
      httpsBusy = false;
    }
  }

  async function setLed(mode, count = 3) {
    try {
      await api('/api/v1/system/led', { method: 'POST', body: JSON.stringify({ mode, count }) });
      onToast(`Onboard LED set to ${mode}`);
      await onRefresh();
    } catch (err) { onToast('Error: ' + err.message); }
  }

  async function saveGpio(e) {
    e.preventDefault();
    const pins = gpioInput
      .split(/[,\s]+/)
      .map((s) => parseInt(s, 10))
      .filter((n) => !Number.isNaN(n) && n >= 2 && n <= 27);
    try {
      await api('/api/v1/system/gpio', { method: 'POST', body: JSON.stringify({ pins }) });
      onToast(pins.length ? `Watching GPIO pins: ${pins.join(', ')}` : 'GPIO watcher cleared');
      await onRefresh();
    } catch (err) { onToast('Error: ' + err.message); }
  }

  async function changePassword(e) {
    e.preventDefault();
    if (newPw !== confirmPw) {
      onToast('Error: new passwords do not match');
      return;
    }
    try {
      await api('/api/v1/system/password', {
        method: 'POST',
        body: JSON.stringify({ current_password: curPw, new_password: newPw }),
      });
      curPw = '';
      newPw = '';
      confirmPw = '';
      onToast('Web Console password updated');
    } catch (err) { onToast('Error: ' + err.message); }
  }

  async function sysAction(path, label) {
    if (!confirm(`${label} PwnPi?`)) return;
    try {
      await api(path, { method: 'POST' });
      onToast(`${label}...`);
    } catch (err) { onToast('Error: ' + err.message); }
  }

  let httpsUrl = $derived(`https://${window.location.hostname}:${status?.https?.port || 8443}/`);
</script>

<div class="page-head">
  <h2>System</h2>
  <p class="muted">
    Live daemon logs, configuration backup/restore, optional HTTPS (TLS), onboard LED, GPIO watcher, password, and power controls.
  </p>
</div>

<!-- Live Log Viewer -->
<div class="card">
  <div class="row between" style="margin-bottom:.65rem">
    <h3 style="margin:0">Live Log Viewer</h3>
    <div class="row" style="gap:.45rem">
      <select bind:value={logSource} style="width:auto">
        <option value="pwnpi">pwnpi.log</option>
        <option value="firstboot">firstboot.log</option>
        <option value="dmesg">dmesg (kernel)</option>
      </select>
      <select bind:value={logLines} style="width:auto">
        <option value={100}>100 lines</option>
        <option value={200}>200 lines</option>
        <option value={500}>500 lines</option>
      </select>
      <label class="check" style="margin:0 .25rem">
        <input type="checkbox" bind:checked={autoRefreshLogs} />
        Auto (3s)
      </label>
      <button type="button" class="btn ghost sm" disabled={logLoading} onclick={loadLogs}>
        {logLoading ? '...' : 'Refresh'}
      </button>
    </div>
  </div>
  <pre class="code" style="max-height:300px;overflow:auto;margin:0;white-space:pre-wrap;word-break:break-word">{logContent}</pre>
</div>

<!-- Backup & Restore -->
<div class="card">
  <h3 style="margin:0 0 .35rem">Config Backup &amp; Restore</h3>
  <p class="muted" style="font-size:.84rem;margin:0 0 .75rem">
    Export or restore all saved templates, triggers, and DuckyScript payloads (<code>/data/db</code> + <code>/data/payloads</code>) as a single <code>.tar.gz</code> archive.
  </p>
  <div class="row" style="gap:.5rem">
    <button type="button" class="btn primary sm" disabled={backupBusy} onclick={downloadBackup}>
      {backupBusy ? 'Preparing...' : 'Download Backup (.tar.gz)'}
    </button>
    <input
      type="file"
      accept=".tar.gz,.tgz,application/gzip"
      bind:this={restoreInputEl}
      style="display:none"
      onchange={handleRestoreFile}
    />
    <button type="button" class="btn ghost sm" disabled={restoreBusy} onclick={() => restoreInputEl?.click()}>
      {restoreBusy ? 'Restoring...' : 'Restore from Backup...'}
    </button>
  </div>
</div>

<!-- Optional HTTPS (Self-Signed TLS) -->
<div class="card">
  <div class="row between" style="margin-bottom:.4rem">
    <h3 style="margin:0">HTTPS (Self-Signed TLS)</h3>
    {#if status?.https?.running}
      <span class="badge-live">Running on :{status.https.port}</span>
    {:else}
      <span class="ep-pill">Disabled</span>
    {/if}
  </div>
  <p class="muted" style="font-size:.84rem;margin:0 0 .75rem">
    Runs an encrypted TLS proxy on port <strong>8443</strong> alongside HTTP (:8000) using an auto-generated self-signed certificate. Useful when managing PwnPi over WiFi.
  </p>
  <div class="row" style="gap:.5rem">
    {#if status?.https?.running}
      <a class="btn primary sm" href={httpsUrl} target="_blank" rel="noreferrer" style="text-decoration:none">
        Open {httpsUrl}
      </a>
      <button type="button" class="btn ghost sm" disabled={httpsBusy} onclick={() => setHttps(true, true)}>
        Regenerate Cert
      </button>
      <button type="button" class="btn danger sm" disabled={httpsBusy} onclick={() => setHttps(false)}>
        Disable HTTPS
      </button>
    {:else}
      <button type="button" class="btn primary sm" disabled={httpsBusy} onclick={() => setHttps(true, false)}>
        {httpsBusy ? 'Starting...' : 'Enable HTTPS (:8443)'}
      </button>
    {/if}
  </div>
</div>

<!-- Onboard ACT LED -->
<div class="card">
  <div class="row between" style="margin-bottom:.6rem">
    <h3 style="margin:0">Onboard ACT LED</h3>
    {#if status?.led?.available}
      <span class="muted mono" style="font-size:.82rem">
        {status.led.name} · trigger: {status.led.trigger}
      </span>
    {/if}
  </div>
  <div class="row" style="gap:.45rem">
    <button type="button" class="btn primary sm" onclick={() => setLed('blink', 3)}>Blink ×3</button>
    <button type="button" class="btn ghost sm" onclick={() => setLed('on')}>Solid On</button>
    <button type="button" class="btn ghost sm" onclick={() => setLed('off')}>Off</button>
    <button type="button" class="btn ghost sm" onclick={() => setLed('heartbeat')}>Heartbeat</button>
    <button type="button" class="btn ghost sm" onclick={() => setLed('mmc0')}>SD Activity (default)</button>
  </div>
</div>

<!-- GPIO Button Watcher -->
<form class="card" onsubmit={saveGpio}>
  <h3 style="margin:0 0 .35rem">GPIO Button Watcher</h3>
  <p class="muted" style="font-size:.84rem;margin:0 0 .65rem">
    Watch BCM GPIO pins (2–27) for a button press to GND (falling edge). Pair with a <strong>GPIO Pin Pressed</strong> rule in the <strong>Triggers</strong> tab.
  </p>
  <div class="row" style="gap:.5rem;align-items:flex-end">
    <label style="flex:1;margin:0">
      Watched BCM Pins (comma-separated, blank to disable)
      <input class="mono" bind:value={gpioInput} placeholder="e.g. 17, 27" />
    </label>
    <button type="submit" class="btn primary" style="height:38px">Save Pins</button>
  </div>
</form>

<!-- Change Web Console Password -->
<form class="card" onsubmit={changePassword}>
  <h3 style="margin:0 0 .85rem">Change Web Console Password</h3>
  <div class="form-grid">
    <label>Current Password <input type="password" bind:value={curPw} required /></label>
    <label>New Password (min 8 chars) <input type="password" minlength="8" bind:value={newPw} required /></label>
    <label>Confirm New Password <input type="password" minlength="8" bind:value={confirmPw} required /></label>
  </div>
  <div class="row" style="margin-top:1rem;padding-top:.85rem;border-top:1px solid var(--border)">
    <button type="submit" class="btn primary">Update Password</button>
  </div>
</form>

<!-- Power -->
<div class="card">
  <h3 style="margin:0 0 .65rem">Power</h3>
  <div class="row">
    <button type="button" class="btn danger" onclick={() => sysAction('/api/v1/system/reboot', 'Reboot')}>Reboot Pi</button>
    <button type="button" class="btn danger" onclick={() => sysAction('/api/v1/system/shutdown', 'Power off')}>Power Off</button>
  </div>
</div>
