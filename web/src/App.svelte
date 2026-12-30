<script>
  import { api, getToken, setToken } from './lib/api.js';
  import HidTab from './components/HidTab.svelte';
  import UsbTab from './components/UsbTab.svelte';
  import TemplatesTab from './components/TemplatesTab.svelte';
  import TriggersTab from './components/TriggersTab.svelte';
  import NetworkTab from './components/NetworkTab.svelte';

  const VALID_TABS = ['dashboard', 'usb', 'hid', 'templates', 'triggers', 'wifi', 'bluetooth', 'network', 'system'];
  const VALID_OS = ['Windows', 'MacOS', 'Linux', 'ChromeOS'];

  function parseHash() {
    const raw = (window.location.hash || '').replace(/^#\/?/, '');
    const parts = raw.split('/').filter(Boolean).map(decodeURIComponent);
    const t = VALID_TABS.includes(parts[0]) ? parts[0] : 'dashboard';
    const os = VALID_OS.find((o) => o.toLowerCase() === (parts[1] || '').toLowerCase()) || 'Windows';
    const cat = parts[2] || 'Prank';
    return { tab: t, os, cat };
  }

  const initial = parseHash();
  let authed = $state(Boolean(getToken()));
  let tab = $state(initial.tab);
  let hidOs = $state(initial.os);
  let hidCat = $state(initial.cat);
  let status = $state(null);
  let toastMsg = $state('');
  let toastTimer = null;

  function navigate(nextTab, nextOs = hidOs, nextCat = hidCat) {
    tab = nextTab;
    hidOs = nextOs;
    hidCat = nextCat;
    const hash = nextTab === 'hid'
      ? `#/hid/${encodeURIComponent(nextOs)}/${encodeURIComponent(nextCat)}`
      : `#/${nextTab}`;
    if (window.location.hash !== hash) {
      window.location.hash = hash;
    }
  }

  $effect(() => {
    const onHash = () => {
      const p = parseHash();
      tab = p.tab;
      hidOs = p.os;
      hidCat = p.cat;
    };
    window.addEventListener('hashchange', onHash);
    if (!window.location.hash) navigate(tab, hidOs, hidCat);
    return () => window.removeEventListener('hashchange', onHash);
  });

  let loginUser = $state('admin');
  let loginPass = $state('');
  let loginErr = $state('');

  let usb = $state({
    enabled: true, use_rndis: true, use_cdc_ecm: true,
    use_hid_keyboard: true, use_hid_mouse: true, use_serial: false,
    use_ums: false, ums_cdrom: false, vid: '', pid: '',
    manufacturer: '', product: '', serial: '', ums_file: '',
    rndis_host_addr: '42:63:65:12:34:56', rndis_dev_addr: '42:63:65:56:34:12',
    ecm_host_addr: '42:63:66:12:34:56', ecm_dev_addr: '42:63:66:56:34:12',
  });
  let wifi = $state({
    mode: 'ap', interface: 'wlan0', country: 'DE', ssid: 'PwnPi',
    psk: '', channel: 6, hidden: false, sta_ssid: '', sta_psk: '',
  });
  let bt = $state({
    enabled: false, name: 'PwnPi', pin: '', discoverable: false,
    pairable: false, nap_enabled: false, nap_bridge: 'bteth',
  });
  let gpioInput = $state('');
  let curPw = $state('');
  let newPw = $state('');
  let confirmPw = $state('');

  function fmtStorage(bytes) {
    if (!bytes) return '0 B';
    const gb = bytes / (1024 * 1024 * 1024);
    if (gb >= 1) return `${gb.toFixed(1)} GB`;
    return `${Math.round(bytes / (1024 * 1024))} MB`;
  }

  function showToast(msg) {
    toastMsg = msg;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => { toastMsg = ''; }, 3000);
  }

  function handleAuthError() {
    setToken('');
    authed = false;
  }

  async function refresh() {
    try {
      const st = await api('/api/v1/status');
      status = st;
      if (st.usb?.settings) usb = { ...usb, ...st.usb.settings };
      if (st.wifi) wifi = { ...wifi, mode: st.wifi.active_mode, country: st.wifi.country, ssid: st.wifi.ssid, channel: st.wifi.channel };
      if (st.bluetooth) bt = { ...bt, ...st.bluetooth };
      if (Array.isArray(st.gpio_pins)) gpioInput = st.gpio_pins.join(', ');
    } catch (err) {
      if (err.status === 401) handleAuthError();
    }
  }

  $effect(() => {
    if (authed) refresh();
  });

  async function handleLogin(e) {
    e.preventDefault();
    loginErr = '';
    try {
      const res = await api('/api/auth/login', {
        method: 'POST',
        body: JSON.stringify({ username: loginUser, password: loginPass }),
      });
      setToken(res.token);
      loginPass = '';
      authed = true;
      await refresh();
    } catch (err) {
      loginErr = err.message;
    }
  }

  async function handleLogout() {
    try { await api('/api/auth/logout', { method: 'POST' }); } catch (_) {}
    handleAuthError();
  }

  async function deployUsb(e) {
    e.preventDefault();
    try {
      await api('/api/v1/usb', { method: 'POST', body: JSON.stringify(usb) });
      showToast('USB gadget deployed');
      await refresh();
    } catch (err) { showToast('Error: ' + err.message); }
  }

  async function deployWifi(e) {
    e.preventDefault();
    try {
      await api('/api/v1/wifi', { method: 'POST', body: JSON.stringify(wifi) });
      showToast('WiFi deployed');
      await refresh();
    } catch (err) { showToast('Error: ' + err.message); }
  }

  async function deployBt(e) {
    e.preventDefault();
    try {
      await api('/api/v1/bluetooth', { method: 'POST', body: JSON.stringify(bt) });
      showToast('Bluetooth updated');
      await refresh();
    } catch (err) { showToast('Error: ' + err.message); }
  }

  async function sysAction(path, label) {
    if (!confirm(`${label} PwnPi?`)) return;
    try {
      await api(path, { method: 'POST' });
      showToast(`${label}...`);
    } catch (err) { showToast('Error: ' + err.message); }
  }

  async function setLed(mode, count = 3) {
    try {
      await api('/api/v1/system/led', { method: 'POST', body: JSON.stringify({ mode, count }) });
      showToast(`Onboard LED set to ${mode}`);
      await refresh();
    } catch (err) { showToast('Error: ' + err.message); }
  }

  async function saveGpio(e) {
    e.preventDefault();
    const pins = gpioInput
      .split(/[,\s]+/)
      .map((s) => parseInt(s, 10))
      .filter((n) => !Number.isNaN(n) && n >= 2 && n <= 27);
    try {
      await api('/api/v1/system/gpio', { method: 'POST', body: JSON.stringify({ pins }) });
      showToast(pins.length ? `Watching GPIO pins: ${pins.join(', ')}` : 'GPIO watcher cleared');
      await refresh();
    } catch (err) { showToast('Error: ' + err.message); }
  }

  async function changePassword(e) {
    e.preventDefault();
    if (newPw !== confirmPw) {
      showToast('Error: new passwords do not match');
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
      showToast('Web Console password updated');
    } catch (err) { showToast('Error: ' + err.message); }
  }
</script>

{#if !authed}
  <div class="center-screen">
    <form class="card login-card" onsubmit={handleLogin}>
      <h1 style="margin:0;color:var(--accent)">PwnPi</h1>
      <p class="muted">USB · WiFi · Bluetooth · HID</p>
      <label>Username <input bind:value={loginUser} autocomplete="username" required /></label>
      <label>Password <input type="password" bind:value={loginPass} autocomplete="current-password" required /></label>
      <button type="submit" class="btn primary">Sign in</button>
      <div class="error">{loginErr}</div>
    </form>
  </div>
{:else}
  <div class="layout">
    <aside class="sidebar">
      <div class="brand">
        <span class="brand-name">PwnPi</span>
        <span class="badge">v{status?.version || '0.1.0'}</span>
      </div>
      <nav>
        {#each [
          ['dashboard', 'Dashboard'],
          ['usb', 'USB Gadget'],
          ['hid', 'HID / DuckyScript'],
          ['templates', 'Templates'],
          ['triggers', 'Triggers'],
          ['wifi', 'WiFi'],
          ['bluetooth', 'Bluetooth'],
          ['network', 'Network & Leases'],
          ['system', 'System'],
        ] as [id, label]}
          <button type="button" class={{ active: tab === id }} onclick={() => { navigate(id); if (id !== 'hid') refresh(); }}>
            {label}
          </button>
        {/each}
      </nav>
      <button type="button" class="btn ghost" onclick={handleLogout}>Sign out</button>
    </aside>

    <main class="content">
      {#if toastMsg}
        <div class="toast">{toastMsg}</div>
      {/if}

      {#if tab === 'dashboard'}
        <h2>Dashboard</h2>
        <div class="grid">
          <div class="card"><div class="muted">USB Gadget</div><div style="font-size:1.1rem;margin-top:.35rem">{status?.usb?.state || '...'} ({status?.usb?.udc || 'none'})</div></div>
          <div class="card"><div class="muted">WiFi</div><div style="font-size:1.1rem;margin-top:.35rem">{status?.wifi?.active_mode || '...'} · {status?.wifi?.ssid || ''} ({status?.wifi?.country || ''})</div></div>
          <div class="card"><div class="muted">Bluetooth</div><div style="font-size:1.1rem;margin-top:.35rem">{status?.bluetooth?.enabled ? `ON (${status.bluetooth.name})` : 'OFF'}</div></div>
          <div class="card"><div class="muted">DHCP Leases</div><div style="font-size:1.1rem;margin-top:.35rem">{status?.leases?.length ?? 0} active</div></div>
          <div class="card"><div class="muted">HID Jobs</div><div style="font-size:1.1rem;margin-top:.35rem">{status?.hid_jobs?.length ?? 0} running</div></div>
          {#if status?.storage}
            <div class="card">
              <div class="muted">SD Storage (/data)</div>
              <div style="font-size:1.1rem;margin-top:.35rem">
                {fmtStorage(status.storage.avail_bytes)} free / {fmtStorage(status.storage.total_bytes)}
                <span class="muted" style="font-size:.82rem">({status.storage.use_pct})</span>
              </div>
            </div>
          {/if}
        </div>
      {:else if tab === 'usb'}
        <UsbTab {status} onDeployed={refresh} onToast={showToast} />
      {:else if tab === 'hid'}
        <HidTab
          layouts={status?.layouts || ['us']}
          activeOs={hidOs}
          activeCat={hidCat}
          onSelectRoute={(os, cat) => navigate('hid', os, cat)}
          onToast={showToast}
          onAuthError={handleAuthError}
        />
      {:else if tab === 'templates'}
        <TemplatesTab bootProfile={status?.boot_profile || 'startup'} onDeployed={refresh} onToast={showToast} />
      {:else if tab === 'triggers'}
        <TriggersTab layouts={status?.layouts || ['us']} onToast={showToast} />
      {:else if tab === 'wifi'}
        <h2>WiFi Access Point / Station</h2>
        <form class="card" onsubmit={deployWifi}>
          <div class="form-grid">
            <label>Mode
              <select bind:value={wifi.mode}>
                <option value="ap">Access Point (WPA2-PSK)</option>
                <option value="sta">Station (Client)</option>
                <option value="sta_failover_ap">STA with AP Failover</option>
                <option value="disabled">Disabled</option>
              </select>
            </label>
            <label>Country Code <input bind:value={wifi.country} maxlength="2" placeholder="DE / US" /></label>
            <label>AP SSID <input bind:value={wifi.ssid} /></label>
            <label>AP Passphrase (blank = generated) <input type="password" bind:value={wifi.psk} /></label>
            <label>Channel <input type="number" min="1" max="13" bind:value={wifi.channel} /></label>
            <label class="check" style="align-self:end;padding-bottom:.45rem"><input type="checkbox" bind:checked={wifi.hidden} /> Hidden SSID</label>
            <label>STA SSID <input bind:value={wifi.sta_ssid} /></label>
            <label>STA Passphrase <input type="password" bind:value={wifi.sta_psk} /></label>
          </div>
          <div class="row" style="margin-top:1rem;padding-top:.85rem;border-top:1px solid var(--border)">
            <button type="submit" class="btn primary">Deploy WiFi</button>
          </div>
        </form>
      {:else if tab === 'bluetooth'}
        <h2>Bluetooth NAP</h2>
        <form class="card" onsubmit={deployBt}>
          <div class="form-grid">
            <label>Device Name <input bind:value={bt.name} /></label>
            <label class="check" style="align-self:end;padding-bottom:.45rem"><input type="checkbox" bind:checked={bt.enabled} /> Enabled</label>
            <label class="check" style="align-self:end;padding-bottom:.45rem"><input type="checkbox" bind:checked={bt.discoverable} /> Discoverable</label>
            <label class="check" style="align-self:end;padding-bottom:.45rem"><input type="checkbox" bind:checked={bt.pairable} /> Pairable</label>
            <label class="check" style="align-self:end;padding-bottom:.45rem"><input type="checkbox" bind:checked={bt.nap_enabled} /> Enable NAP Bridge (bteth)</label>
          </div>
          <div class="row" style="margin-top:1rem;padding-top:.85rem;border-top:1px solid var(--border)">
            <button type="submit" class="btn primary">Deploy Bluetooth</button>
          </div>
        </form>
      {:else if tab === 'network'}
        <NetworkTab {status} onDeployed={refresh} onToast={showToast} />
      {:else if tab === 'system'}
        <h2>System</h2>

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

        <form class="card" onsubmit={saveGpio}>
          <h3 style="margin-top:0">GPIO Button Watcher</h3>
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

        <div class="card">
          <h3 style="margin-top:0">Power</h3>
          <div class="row">
            <button type="button" class="btn danger" onclick={() => sysAction('/api/v1/system/reboot', 'Reboot')}>Reboot Pi</button>
            <button type="button" class="btn danger" onclick={() => sysAction('/api/v1/system/shutdown', 'Power off')}>Power Off</button>
          </div>
        </div>
      {/if}
    </main>
  </div>
{/if}
