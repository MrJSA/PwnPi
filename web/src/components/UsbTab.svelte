<script>
  import { api } from '../lib/api.js';

  const USB_ENDPOINT_MAX = 7;

  const USB_FUNCTIONS = [
    {
      key: 'use_rndis',
      name: 'RNDIS',
      cost: 2,
      what: 'USB Ethernet adapter for Windows hosts (auto-binds Microsoft Remote NDIS driver).',
    },
    {
      key: 'use_cdc_ecm',
      name: 'CDC ECM',
      cost: 2,
      what: 'USB Ethernet adapter for Linux and macOS hosts (bridged with RNDIS on usbeth).',
    },
    {
      key: 'use_hid_keyboard',
      name: 'HID Keyboard',
      cost: 1,
      what: 'Standard USB keyboard (/dev/hidg0) for Quick Type and DuckyScript payloads.',
    },
    {
      key: 'use_hid_mouse',
      name: 'HID Mouse',
      cost: 1,
      what: '3-button relative USB mouse (/dev/hidg1) for pointer movement and clicks.',
    },
    {
      key: 'use_serial',
      name: 'USB Serial (ACM)',
      cost: 2,
      what: 'Virtual COM / ttyACM serial port (/dev/ttyGS0) on the target host.',
    },
    {
      key: 'use_ums',
      name: 'Mass Storage',
      cost: 2,
      what: 'Emulated USB flash drive or read-only CD-ROM backed by an image file on /data/ums/.',
    },
  ];

  let { status = null, onDeployed, onToast } = $props();

  let draft = $state({
    enabled: true,
    use_rndis: true,
    use_cdc_ecm: true,
    use_hid_keyboard: true,
    use_hid_mouse: true,
    use_serial: false,
    use_ums: false,
    ums_cdrom: false,
    vid: '0x1d6b',
    pid: '0x0104',
    manufacturer: 'PwnPi',
    product: 'PwnPi Composite Gadget',
    serial: 'pwnpi0001',
    ums_file: '',
    rndis_host_addr: '42:63:65:12:34:56',
    rndis_dev_addr: '42:63:65:56:34:12',
    ecm_host_addr: '42:63:66:12:34:56',
    ecm_dev_addr: '42:63:66:56:34:12',
  });

  let dirty = $state(false);
  let deploying = $state(false);
  let creatingUms = $state(false);
  let deletingUms = $state('');
  let showCustomPath = $state(false);
  let newUmsName = $state('drive-2gb.img');
  let newUmsLabel = $state('PWNPI');
  let newUmsSizeMb = $state(2048);

  function formatBytes(bytes) {
    if (!bytes) return '0 B';
    const gb = bytes / (1024 * 1024 * 1024);
    if (gb >= 1) return `${gb % 1 === 0 ? gb.toFixed(0) : gb.toFixed(1)} GB`;
    const mb = bytes / (1024 * 1024);
    if (mb >= 1) return `${Math.round(mb)} MB`;
    return `${Math.round(bytes / 1024)} KB`;
  }

  function suggestNameForSize(sizeMb) {
    const tag = sizeMb >= 1024 ? `${sizeMb / 1024}gb` : `${sizeMb}mb`;
    return `drive-${tag}.img`;
  }

  let umsImages = $derived.by(() => {
    if (status?.ums_images?.length) return status.ums_images;
    return (status?.ums_files || []).map((path) => ({
      name: path.split('/').pop(),
      path,
      size_bytes: 0,
    }));
  });

  let mountedUmsPath = $derived(
    status?.usb?.settings?.enabled && status?.usb?.settings?.use_ums
      ? status.usb.settings.ums_file
      : ''
  );

  async function createUmsImage() {
    creatingUms = true;
    try {
      const name = newUmsName.trim() || suggestNameForSize(Number(newUmsSizeMb));
      const res = await api('/api/v1/ums/create', {
        method: 'POST',
        body: JSON.stringify({
          name,
          size_mb: Number(newUmsSizeMb),
          label: newUmsLabel.trim() || 'PWNPI',
        }),
      });
      draft.ums_file = res.path;
      dirty = true;
      const label = newUmsSizeMb >= 1024 ? `${(newUmsSizeMb / 1024).toFixed(newUmsSizeMb % 1024 ? 1 : 0)} GB` : `${newUmsSizeMb} MB`;
      onToast(`Created ${label} FAT32 drive (${name}) — click Deploy composition to mount it.`);
      await onDeployed();
    } catch (err) {
      onToast('Error: ' + err.message);
    } finally {
      creatingUms = false;
    }
  }

  async function deleteUmsImage(img) {
    if (!confirm(`Delete ${img.name} (${formatBytes(img.size_bytes)}) from the SD card?`)) return;
    deletingUms = img.name;
    try {
      await api(`/api/v1/ums/${encodeURIComponent(img.name)}`, { method: 'DELETE' });
      if (draft.ums_file === img.path) {
        draft.ums_file = '';
        dirty = true;
      }
      onToast(`Deleted ${img.name}`);
      await onDeployed();
    } catch (err) {
      onToast('Error: ' + err.message);
    } finally {
      deletingUms = '';
    }
  }

  $effect(() => {
    if (!dirty && status?.usb?.settings) {
      draft = { ...draft, ...status.usb.settings };
    }
  });

  let endpointsUsed = $derived(
    draft.enabled
      ? USB_FUNCTIONS.reduce((sum, fn) => sum + (draft[fn.key] ? fn.cost : 0), 0)
      : 0
  );

  let anyEnabled = $derived(USB_FUNCTIONS.some((fn) => draft[fn.key]));
  let overBudget = $derived(endpointsUsed > USB_ENDPOINT_MAX);
  let emptyEnabled = $derived(draft.enabled && !anyEnabled);

  let activeChips = $derived.by(() => {
    const s = status?.usb?.settings;
    if (!s || !s.enabled) return [];
    return USB_FUNCTIONS.filter((fn) => s[fn.key]).map((fn) => {
      let detail = '';
      if (fn.key === 'use_hid_keyboard' && status?.usb?.keyboard_dev) detail = status.usb.keyboard_dev;
      else if (fn.key === 'use_hid_mouse' && status?.usb?.mouse_dev) detail = status.usb.mouse_dev;
      else if (fn.key === 'use_serial' && status?.usb?.serial_dev) detail = status.usb.serial_dev;
      else if ((fn.key === 'use_rndis' || fn.key === 'use_cdc_ecm') && status?.usb?.net_interfaces?.length) detail = 'usbeth';
      return { name: fn.name, detail };
    });
  });

  function discard() {
    if (status?.usb?.settings) {
      draft = { ...draft, ...status.usb.settings };
    }
    dirty = false;
  }

  async function deploy(e) {
    e.preventDefault();
    if (overBudget) {
      onToast(`Too many functions: needs ${endpointsUsed}/${USB_ENDPOINT_MAX} USB endpoints.`);
      return;
    }
    if (emptyEnabled) {
      onToast('Tick at least one USB function, or uncheck "Gadget enabled".');
      return;
    }

    const onUsbLink = window.location.hostname === '172.16.0.1';
    const keepsEth = draft.enabled && (draft.use_rndis || draft.use_cdc_ecm);
    let warn = 'Re-composing tears down every USB function and rebuilds it with these settings.';
    if (onUsbLink && !keepsEth) {
      warn += '\n\nWARNING: You are connected over USB Ethernet (172.16.0.1) and both RNDIS and CDC ECM are OFF. This will disconnect this browser session (use WiFi 172.24.0.1 to reconnect).';
    } else if (onUsbLink) {
      warn += '\n\nYou are connected over USB Ethernet — the link will briefly drop for ~3 seconds while the gadget re-enumerates.';
    }
    if (!confirm(warn)) return;

    deploying = true;
    try {
      if (draft.enabled && draft.use_ums && !draft.ums_file.trim() && !draft.ums_cdrom) {
        const created = await api('/api/v1/ums/create', {
          method: 'POST',
          body: JSON.stringify({
            name: newUmsName.trim() || 'flashdrive.img',
            size_mb: Number(newUmsSizeMb),
            label: newUmsLabel.trim() || 'PWNPI',
          }),
        });
        draft.ums_file = created.path;
      }
      await api('/api/v1/usb', { method: 'POST', body: JSON.stringify(draft) });
      dirty = false;
      onToast('USB composition deployed');
      await onDeployed();
    } catch (err) {
      const isNetDrop =
        err instanceof TypeError || /failed to fetch|networkerror|load failed/i.test(err?.message || '');
      if (onUsbLink && isNetDrop) {
        if (!keepsEth) {
          dirty = false;
          onToast('USB Ethernet disabled — reconnect over WiFi at http://172.24.0.1:8000');
        } else {
          onToast('USB gadget re-enumerating — reconnecting...');
          let reconnected = false;
          for (let i = 0; i < 12; i++) {
            await new Promise((r) => setTimeout(r, 1000));
            try {
              await api('/api/v1/status');
              reconnected = true;
              break;
            } catch {
              // still re-enumerating
            }
          }
          if (reconnected) {
            dirty = false;
            await onDeployed();
            onToast('USB composition deployed');
          } else {
            onToast('USB re-enumerated — refresh the page once 172.16.0.1 comes back');
          }
        }
      } else {
        onToast('Error: ' + err.message);
      }
    } finally {
      deploying = false;
    }
  }
</script>

<div class="page-head">
  <h2>Cable</h2>
  <p class="muted">
    The USB side of the device: what it claims to be, and which functions it exposes to a host when the cable goes in.
  </p>
</div>

<!-- Live status strip -->
<div class="card cable-strip">
  <div class="row between" style="margin-bottom:.65rem">
    <div class="row" style="gap:.5rem">
      <span class={{ 'status-dot': true, on: status?.usb?.state === 'configured' }}></span>
      <strong>{status?.usb?.state || 'unknown'}</strong>
      {#if status?.usb?.udc}
        <span class="muted" style="font-size:.82rem">UDC: {status.usb.udc}</span>
      {/if}
    </div>
    {#if status?.usb?.settings}
      <span class="muted mono" style="font-size:.82rem">
        {status.usb.settings.vid}:{status.usb.settings.pid} · {status.usb.settings.product}
      </span>
    {/if}
  </div>

  {#if activeChips.length > 0}
    <div class="chip-row">
      {#each activeChips as chip}
        <span class="chip">
          {chip.name}{#if chip.detail}<span class="chip-sub">{chip.detail}</span>{/if}
        </span>
      {/each}
    </div>
  {:else}
    <div class="muted" style="font-size:.86rem">USB gadget is switched off or has no active functions.</div>
  {/if}
</div>

<!-- Composition editor -->
<form class="card" onsubmit={deploy}>
  <div class="row between" style="margin-bottom:.85rem">
    <h3 style="margin:0">Composition</h3>
    <div class={{ 'ep-meter': true, over: overBudget }}>
      <span class="ep-label">USB Endpoints: <strong>{endpointsUsed} / {USB_ENDPOINT_MAX}</strong></span>
      <div class="ep-bar">
        <div class="ep-fill" style={`width:${Math.min(100, (endpointsUsed / USB_ENDPOINT_MAX) * 100)}%`}></div>
      </div>
    </div>
  </div>

  {#if overBudget}
    <div class="banner-warn">
      This composition needs <strong>{endpointsUsed}</strong> endpoints, but the Pi Zero W dwc2 controller has only <strong>{USB_ENDPOINT_MAX}</strong>.
      Turn off RNDIS or CDC ECM (2 ep each) to free room for Mass Storage or Serial.
    </div>
  {:else if emptyEnabled}
    <div class="banner-warn">
      An enabled gadget must expose at least one function. Tick a function below or uncheck <strong>Gadget enabled</strong>.
    </div>
  {/if}

  <div class="usb-grid-2">
    <!-- Left column: Functions -->
    <div>
      <p class="muted" style="font-size:.84rem;margin:0 0 .75rem">
        Each of these is a separate device the host sets up. You can present several at once.
      </p>

      <div class="fn-list">
        {#each USB_FUNCTIONS as fn}
          <label class={{ 'fn-choice': true, selected: draft[fn.key] }}>
            <input
              type="checkbox"
              bind:checked={draft[fn.key]}
              onchange={() => { dirty = true; }}
            />
            <span class="fn-body">
              <span class="fn-head">
                <span class="fn-name">{fn.name}</span>
                <span class="ep-pill">{fn.cost} ep</span>
              </span>
              <span class="fn-what">{fn.what}</span>
            </span>
          </label>
        {/each}
      </div>

      {#if draft.use_ums}
        <div class="ums-box">
          <div class="row between" style="margin-bottom:.5rem">
            <strong style="font-size:.88rem">USB Drive Image</strong>
            <button type="button" class="btn ghost sm" onclick={() => { showCustomPath = !showCustomPath; }}>
              {showCustomPath ? 'Hide path' : 'Custom path'}
            </button>
          </div>

          {#if umsImages.length > 0}
            <div class="ums-list">
              {#each umsImages as img}
                {@const isSelected = draft.ums_file === img.path}
                {@const isMounted = mountedUmsPath === img.path}
                <div class={{ 'ums-row': true, selected: isSelected }}>
                  <label class="ums-pick">
                    <input
                      type="radio"
                      name="ums_drive"
                      checked={isSelected}
                      onchange={() => { draft.ums_file = img.path; dirty = true; }}
                    />
                    <span class="mono" style="font-size:.86rem">{img.name}</span>
                    {#if img.size_bytes}
                      <span class="ep-pill">{formatBytes(img.size_bytes)}</span>
                    {/if}
                    {#if isMounted}
                      <span class="badge-live">Mounted</span>
                    {/if}
                  </label>
                  <button
                    type="button"
                    class="btn ghost sm"
                    disabled={isMounted || deletingUms === img.name}
                    title={isMounted ? 'Switch drives or disable Mass Storage before deleting' : 'Delete image'}
                    onclick={() => deleteUmsImage(img)}
                  >
                    {deletingUms === img.name ? '...' : 'Delete'}
                  </button>
                </div>
              {/each}
            </div>
          {:else}
            <p class="muted" style="font-size:.82rem;margin:0 0 .5rem">
              No drive images yet — create one below or click <strong>Deploy composition</strong> to auto-create one.
            </p>
          {/if}

          <div class="ums-create">
            <div class="muted" style="font-size:.78rem;margin-bottom:.35rem">Create a new FAT32 drive on SD card:</div>
            <div class="row" style="gap:.45rem;align-items:flex-end;flex-wrap:wrap">
              <label style="flex:1;min-width:130px;margin:0">
                Image File
                <input bind:value={newUmsName} placeholder="drive-2gb.img" />
              </label>
              <label style="width:125px;margin:0">
                Drive Label
                <input bind:value={newUmsLabel} maxlength="11" placeholder="PWNPI" />
              </label>
              <label style="width:96px;margin:0">
                Size
                <select
                  bind:value={newUmsSizeMb}
                  onchange={() => { newUmsName = suggestNameForSize(Number(newUmsSizeMb)); }}
                >
                  <option value={64}>64 MB</option>
                  <option value={256}>256 MB</option>
                  <option value={512}>512 MB</option>
                  <option value={1024}>1 GB</option>
                  <option value={2048}>2 GB</option>
                  <option value={4096}>4 GB</option>
                </select>
              </label>
              <button type="button" class="btn primary sm" style="height:36px" disabled={creatingUms} onclick={createUmsImage}>
                {creatingUms ? 'Creating...' : '+ Create & Select'}
              </button>
            </div>
          </div>

          {#if showCustomPath}
            <label style="margin-top:.55rem">
              Custom backing file path
              <input class="mono" bind:value={draft.ums_file} oninput={() => { dirty = true; }} placeholder="/data/ums/drive-2gb.img" />
            </label>
          {/if}

          <div class="row between" style="margin-top:.6rem">
            <label class="check">
              <input type="checkbox" bind:checked={draft.ums_cdrom} onchange={() => { dirty = true; }} />
              Read-only CD-ROM mode (for .iso images)
            </label>
          </div>

          {#if draft.ums_file && draft.ums_file !== mountedUmsPath}
            <div class="ums-hint">
              Selected <strong>{draft.ums_file.split('/').pop()}</strong> — click <strong>Deploy composition</strong> below to mount it.
            </div>
          {/if}
        </div>
      {/if}

      <label class="check" style="margin-top:.85rem;padding-top:.65rem;border-top:1px solid var(--border)">
        <input type="checkbox" bind:checked={draft.enabled} onchange={() => { dirty = true; }} />
        <span><strong>Gadget enabled</strong></span>
      </label>
    </div>

    <!-- Right column: Identity -->
    <div class="id-col">
      <p class="muted" style="font-size:.84rem;margin:0 0 .75rem">
        USB device descriptors reported to the target host during enumeration.
      </p>
      <label>Vendor ID <input class="mono" bind:value={draft.vid} oninput={() => { dirty = true; }} placeholder="0x1d6b" /></label>
      <label>Product ID <input class="mono" bind:value={draft.pid} oninput={() => { dirty = true; }} placeholder="0x0104" /></label>
      <label>Manufacturer <input bind:value={draft.manufacturer} oninput={() => { dirty = true; }} /></label>
      <label>Product <input bind:value={draft.product} oninput={() => { dirty = true; }} /></label>
      <label>Serial <input class="mono" bind:value={draft.serial} oninput={() => { dirty = true; }} /></label>
    </div>
  </div>

  <div class="row" style="margin-top:1rem;padding-top:.85rem;border-top:1px solid var(--border)">
    <button type="submit" class="btn primary" disabled={deploying || overBudget || emptyEnabled}>
      {deploying ? 'Deploying...' : 'Deploy composition'}
    </button>
    <button type="button" class="btn ghost" disabled={!dirty || deploying} onclick={discard}>
      Discard changes
    </button>
  </div>
</form>
