<script>
  import { api } from '../lib/api.js';
  import FolderTree from './FolderTree.svelte';

  const OS_TABS = ['Windows', 'MacOS', 'Linux', 'ChromeOS'];
  const DEFAULT_CATEGORIES = [
    'General',
    'Recon',
    'Credentials',
    'Exfiltration',
    'Execution',
    'Remote Access',
    'Phishing',
    'Prank',
    'Incident Response',
  ];

  let {
    layouts = ['us'],
    activeOs = 'Windows',
    activeCat = 'Prank',
    onSelectRoute,
    onToast,
    onAuthError,
  } = $props();

  let selectedLayout = $state(localStorage.getItem('pwnpi_layout') || (layouts.includes('de') ? 'de' : layouts[0] || 'us'));
  let payloadItems = $state([]);
  let loadError = $state('');
  let search = $state('');
  let newFolder = $state('');
  let typeText = $state('');
  let editorPath = $state('');
  let editorScript = $state('');
  let openFolders = $state(new Set(JSON.parse(localStorage.getItem('pwnpi_open_folders') || '[]')));
  let draggingPath = $state('');
  let rootDropOver = $state(false);
  let catDropOver = $state('');
  let fileInputEl = $state(null);
  let mouseStep = $state(40);
  let jigglerOn = $state(false);
  let jigglerDir = 1;

  async function sendMouse(buttons, dx, dy, wheel = 0) {
    try {
      await api('/api/v1/hid/mouse', {
        method: 'POST',
        body: JSON.stringify({ buttons, dx, dy, wheel }),
      });
      if (buttons !== 0) {
        await api('/api/v1/hid/mouse', {
          method: 'POST',
          body: JSON.stringify({ buttons: 0, dx: 0, dy: 0, wheel: 0 }),
        });
      }
    } catch (err) {
      onToast('Mouse error: ' + err.message);
    }
  }

  $effect(() => {
    if (!jigglerOn) return;
    const id = setInterval(() => {
      jigglerDir = -jigglerDir;
      sendMouse(0, jigglerDir * 6, 0, 0);
    }, 8000);
    return () => clearInterval(id);
  });

  $effect(() => {
    if (layouts.length && !layouts.includes(selectedLayout)) {
      selectedLayout = layouts.includes('de') ? 'de' : layouts[0];
    }
  });

  function persistLayout(val) {
    selectedLayout = val;
    try { localStorage.setItem('pwnpi_layout', val); } catch (_) {}
  }

  function toggleFolder(path, isOpen) {
    const next = new Set(openFolders);
    if (isOpen) next.add(path);
    else next.delete(path);
    openFolders = next;
    try { localStorage.setItem('pwnpi_open_folders', JSON.stringify([...next])); } catch (_) {}
  }

  function countScripts(nodes) {
    let n = 0;
    for (const item of nodes || []) {
      if (item.is_dir) n += countScripts(item.children);
      else n += 1;
    }
    return n;
  }

  function filterNodes(nodes, q) {
    if (!q) return nodes;
    const ql = q.toLowerCase();
    const out = [];
    for (const n of nodes) {
      if (n.is_dir) {
        const kids = filterNodes(n.children || [], q);
        if (kids.length || n.name.toLowerCase().includes(ql)) {
          out.push({ ...n, children: kids });
        }
      } else if (n.name.toLowerCase().includes(ql)) {
        out.push(n);
      }
    }
    return out;
  }

  // Build the category subtabs for the active OS (always the 9 defaults + any extra custom folders)
  let categoryList = $derived.by(() => {
    const osNode = payloadItems.find((n) => n.is_dir && n.name.toLowerCase() === activeOs.toLowerCase());
    const existing = osNode ? (osNode.children || []) : [];
    const byName = new Map(existing.filter((n) => n.is_dir).map((n) => [n.name.toLowerCase(), n]));
    const out = [];
    for (const cat of DEFAULT_CATEGORIES) {
      const found = byName.get(cat.toLowerCase());
      if (found) {
        out.push({ name: cat, path: found.path, count: countScripts(found.children), children: found.children || [] });
        byName.delete(cat.toLowerCase());
      } else {
        out.push({ name: cat, path: `${activeOs}/${cat}`, count: 0, children: [] });
      }
    }
    for (const extra of byName.values()) {
      out.push({ name: extra.name, path: extra.path, count: countScripts(extra.children), children: extra.children || [] });
    }
    return out;
  });

  let activeCategoryObj = $derived.by(() => {
    return categoryList.find((c) => c.name.toLowerCase() === activeCat.toLowerCase()) || categoryList[0];
  });

  let visibleNodes = $derived.by(() => {
    const children = activeCategoryObj ? activeCategoryObj.children : [];
    return filterNodes(children, search.trim());
  });

  function scopeToActiveCategory(raw) {
    const p = raw.trim().replace(/^\/+/, '');
    if (/^(Windows|MacOS|Linux|ChromeOS)\//i.test(p)) return p;
    return `${activeOs}/${activeCategoryObj.name}/${p}`;
  }

  export async function refreshPayloads() {
    loadError = '';
    try {
      const res = await api('/api/v1/payloads');
      payloadItems = res.items || [];
    } catch (err) {
      if (err.status === 401) { onAuthError(); return; }
      loadError = err.message;
    }
  }

  $effect(() => {
    refreshPayloads();
  });

  async function handleType(e) {
    e.preventDefault();
    try {
      await api('/api/v1/hid/type', {
        method: 'POST',
        body: JSON.stringify({ text: typeText, layout: selectedLayout, delay_ms: 0 }),
      });
      onToast(`Typed (${selectedLayout.toUpperCase()})`);
    } catch (err) { onToast('Error: ' + err.message); }
  }

  async function handleCreateFolder(e) {
    e.preventDefault();
    if (!newFolder.trim()) return;
    const path = scopeToActiveCategory(newFolder);
    try {
      await api('/api/v1/payloads/folder', { method: 'POST', body: JSON.stringify({ path }) });
      newFolder = '';
      toggleFolder(path, true);
      onToast('Subfolder created: ' + path);
      await refreshPayloads();
    } catch (err) { onToast('Error: ' + err.message); }
  }

  async function handleSave() {
    let raw = editorPath.trim();
    if (!raw) { onToast('Enter a script filename (e.g. hello.txt)'); return; }
    if (!raw.includes('.')) raw += '.txt';
    const path = scopeToActiveCategory(raw);
    editorPath = path;
    try {
      await api('/api/v1/payloads/file', {
        method: 'POST',
        body: JSON.stringify({ path, content: editorScript }),
      });
      const folder = path.includes('/') ? path.slice(0, path.lastIndexOf('/')) : '';
      if (folder) toggleFolder(folder, true);
      onToast('Saved ' + path);
      await refreshPayloads();
    } catch (err) { onToast('Error: ' + err.message); }
  }

  async function handleRunEditor(e) {
    e.preventDefault();
    try {
      await api('/api/v1/hid/ducky', {
        method: 'POST',
        body: JSON.stringify({ name: editorPath || 'editor.txt', script: editorScript, layout: selectedLayout }),
      });
      onToast(`Running editor script (${selectedLayout.toUpperCase()})`);
    } catch (err) { onToast('Error: ' + err.message); }
  }

  async function handleCancelAll() {
    try {
      await api('/api/v1/hid/cancel', { method: 'POST' });
      onToast('HID jobs cancelled');
    } catch (err) { onToast('Error: ' + err.message); }
  }

  async function runSaved(path) {
    try {
      await api('/api/v1/payloads/run', {
        method: 'POST',
        body: JSON.stringify({ path, layout: selectedLayout }),
      });
      onToast(`Running ${path} (${selectedLayout.toUpperCase()})`);
    } catch (err) { onToast('Error: ' + err.message); }
  }

  async function editSaved(path) {
    try {
      const res = await api('/api/v1/payloads/file?path=' + encodeURIComponent(path));
      editorPath = res.path;
      editorScript = res.content;
      onToast('Loaded ' + path);
    } catch (err) { onToast('Error: ' + err.message); }
  }

  function newScriptIn(folderPath) {
    editorPath = folderPath + '/new-script.txt';
    editorScript = '';
  }

  async function deleteEntry(path) {
    if (!confirm(`Delete "${path}"?`)) return;
    try {
      await api('/api/v1/payloads/file?path=' + encodeURIComponent(path), { method: 'DELETE' });
      toggleFolder(path, false);
      onToast('Deleted ' + path);
      await refreshPayloads();
    } catch (err) { onToast('Error: ' + err.message); }
  }

  async function moveEntry(fromPath, toDir) {
    draggingPath = '';
    rootDropOver = false;
    catDropOver = '';
    const parent = fromPath.includes('/') ? fromPath.slice(0, fromPath.lastIndexOf('/')) : '';
    if (parent === toDir) return;
    try {
      const res = await api('/api/v1/payloads/move', {
        method: 'POST',
        body: JSON.stringify({ from: fromPath, to_dir: toDir }),
      });
      if (editorPath === fromPath && res.path) {
        editorPath = res.path;
      }
      toggleFolder(toDir, true);
      onToast(`Moved to ${res.path || toDir}`);
      await refreshPayloads();
    } catch (err) {
      onToast('Move error: ' + err.message);
    }
  }

  async function uploadFiles(files, toDir) {
    rootDropOver = false;
    catDropOver = '';
    if (!files || files.length === 0) return;
    let uploaded = 0;
    for (const file of files) {
      if (file.size > 1024 * 1024) {
        onToast(`Skipped ${file.name} (max 1 MB)`);
        continue;
      }
      let safeName = file.name.trim().replace(/[\\/]+/g, '_').replace(/^\.+/, '');
      if (!safeName) continue;
      if (!safeName.includes('.')) safeName += '.txt';
      const targetPath = `${toDir}/${safeName}`;
      try {
        const content = await file.text();
        await api('/api/v1/payloads/file', {
          method: 'POST',
          body: JSON.stringify({ path: targetPath, content }),
        });
        uploaded++;
      } catch (err) {
        onToast(`Upload failed for ${file.name}: ${err.message}`);
      }
    }
    if (uploaded > 0) {
      toggleFolder(toDir, true);
      onToast(`Uploaded ${uploaded} script${uploaded > 1 ? 's' : ''} to ${toDir}`);
      await refreshPayloads();
    }
  }
</script>

<h2>HID Keyboard &amp; DuckyScript</h2>

<div class="card">
  <h3>Quick Type</h3>
  <form class="row" onsubmit={handleType}>
    <input class="grow" bind:value={typeText} placeholder="Text to type on target..." required />
    <select value={selectedLayout} onchange={(e) => persistLayout(e.currentTarget.value)}>
      {#each layouts as l}
        <option value={l}>{l.toUpperCase()}</option>
      {/each}
    </select>
    <button type="submit" class="btn primary">Type</button>
  </form>
</div>

<div class="card">
  <div class="row between">
    <div class="os-tabs">
      {#each OS_TABS as os}
        <button
          type="button"
          class="os-tab"
          class:active={activeOs === os}
          onclick={() => onSelectRoute(os, activeCategoryObj.name)}
        >
          {os}
        </button>
      {/each}
    </div>
    <form class="row" onsubmit={handleCreateFolder}>
      <input bind:value={newFolder} placeholder={`New subfolder in ${activeCategoryObj.name}`} required />
      <button type="submit" class="btn ghost">+ Subfolder</button>
      <input
        type="file"
        multiple
        accept=".txt,.ducky,.dd,text/plain"
        bind:this={fileInputEl}
        style="display:none"
        onchange={(e) => {
          const files = Array.from(e.currentTarget.files || []);
          e.currentTarget.value = '';
          uploadFiles(files, `${activeOs}/${activeCategoryObj.name}`);
        }}
      />
      <button type="button" class="btn ghost" onclick={() => fileInputEl?.click()}>Upload</button>
    </form>
  </div>

  <div class="cat-tabs">
    {#each categoryList as cat (cat.name)}
      <button
        type="button"
        class={{ 'cat-tab': true, active: activeCategoryObj.name === cat.name, 'drop-target': catDropOver === cat.path }}
        onclick={() => onSelectRoute(activeOs, cat.name)}
        ondragover={(e) => { e.preventDefault(); catDropOver = cat.path; }}
        ondragleave={() => { if (catDropOver === cat.path) catDropOver = ''; }}
        ondrop={(e) => {
          e.preventDefault();
          catDropOver = '';
          if (e.dataTransfer?.files?.length > 0) {
            uploadFiles(Array.from(e.dataTransfer.files), cat.path);
            return;
          }
          const src = e.dataTransfer.getData('text/plain') || draggingPath;
          if (src) moveEntry(src, cat.path);
        }}
      >
        {cat.name}{#if cat.count > 0}<span class="cat-count">({cat.count})</span>{/if}
      </button>
    {/each}
  </div>

  <div class="row" style="margin:.7rem 0">
    <input class="grow" bind:value={search} placeholder={`Filter scripts in ${activeOs} / ${activeCategoryObj.name}...`} />
    <span class="muted" style="font-size:.82rem">Layout: {selectedLayout.toUpperCase()}</span>
  </div>

  <div
    class={{ 'root-dropzone': true, active: rootDropOver }}
    role="region"
    aria-label="Drop scripts to upload or move to category root"
    ondragover={(e) => {
      e.preventDefault();
      e.dataTransfer.dropEffect = e.dataTransfer?.types?.includes('Files') ? 'copy' : 'move';
      rootDropOver = true;
    }}
    ondragleave={() => { rootDropOver = false; }}
    ondrop={(e) => {
      e.preventDefault();
      rootDropOver = false;
      if (e.dataTransfer?.files?.length > 0) {
        uploadFiles(Array.from(e.dataTransfer.files), `${activeOs}/${activeCategoryObj.name}`);
        return;
      }
      const src = e.dataTransfer.getData('text/plain') || draggingPath;
      if (src) moveEntry(src, `${activeOs}/${activeCategoryObj.name}`);
    }}
  >
    {#if draggingPath}
      Drop here to move out to <strong>{activeOs} / {activeCategoryObj.name}</strong> (root) — or drop onto any subfolder / category tab
    {:else}
      Drag &amp; drop script files from your computer here to upload into <strong>{activeOs} / {activeCategoryObj.name}</strong> — or directly onto any subfolder below
    {/if}
  </div>

  {#if loadError}
    <div class="error">Failed loading scripts: {loadError}</div>
  {:else if visibleNodes.length > 0}
    <div class="tree">
      <FolderTree
        nodes={visibleNodes}
        {openFolders}
        {draggingPath}
        onToggle={toggleFolder}
        onRun={runSaved}
        onEdit={editSaved}
        onNewIn={newScriptIn}
        onDelete={deleteEntry}
        onMove={moveEntry}
        onUploadFiles={uploadFiles}
        onDragStart={(p) => { draggingPath = p; }}
        onDragEnd={() => { draggingPath = ''; rootDropOver = false; catDropOver = ''; }}
      />
    </div>
  {:else}
    <div class="muted" style="font-size:.86rem">
      No scripts in <strong>{activeOs} / {activeCategoryObj.name}</strong> yet. Save one below or create a subfolder.
    </div>
  {/if}
</div>

<div class="card">
  <h3>DuckyScript 1.0 / 2.0 / 3.0 Editor</h3>
  <form onsubmit={handleRunEditor}>
    <div class="row">
      <input class="grow" bind:value={editorPath} placeholder={`Filename in ${activeOs}/${activeCategoryObj.name} (e.g. myscript.txt)`} />
      <select value={selectedLayout} onchange={(e) => persistLayout(e.currentTarget.value)}>
        {#each layouts as l}
          <option value={l}>{l.toUpperCase()}</option>
        {/each}
      </select>
      <button type="button" class="btn ghost" onclick={handleSave}>Save to SD</button>
      <button type="submit" class="btn primary">&#9654; Run Editor</button>
      <button type="button" class="btn danger" onclick={handleCancelAll}>Stop All</button>
    </div>
    <textarea
      rows="10"
      bind:value={editorScript}
      placeholder="DELAY 500&#10;GUI r&#10;DELAY 300&#10;STRING notepad&#10;ENTER"
    ></textarea>
  </form>
</div>

<div class="card">
  <div class="row between" style="margin-bottom:.65rem">
    <h3 style="margin:0">HID Mouse &amp; Jiggler</h3>
    <label class="check">
      <input type="checkbox" bind:checked={jigglerOn} />
      <span><strong>Mouse Jiggler</strong> {jigglerOn ? '(active · every 8s)' : '(off)'}</span>
    </label>
  </div>
  <div class="row" style="gap:.45rem;flex-wrap:wrap">
    <button type="button" class="btn ghost sm" onclick={() => sendMouse(0, 0, -Number(mouseStep))}>↑ Up</button>
    <button type="button" class="btn ghost sm" onclick={() => sendMouse(0, 0, Number(mouseStep))}>↓ Down</button>
    <button type="button" class="btn ghost sm" onclick={() => sendMouse(0, -Number(mouseStep), 0)}>← Left</button>
    <button type="button" class="btn ghost sm" onclick={() => sendMouse(0, Number(mouseStep), 0)}>→ Right</button>
    <span class="muted">|</span>
    <button type="button" class="btn primary sm" onclick={() => sendMouse(1, 0, 0)}>Left Click</button>
    <button type="button" class="btn ghost sm" onclick={() => sendMouse(2, 0, 0)}>Right Click</button>
    <button type="button" class="btn ghost sm" onclick={() => sendMouse(4, 0, 0)}>Middle Click</button>
    <span class="muted">|</span>
    <button type="button" class="btn ghost sm" onclick={() => sendMouse(0, 0, 0, 3)}>Scroll ↑</button>
    <button type="button" class="btn ghost sm" onclick={() => sendMouse(0, 0, 0, -3)}>Scroll ↓</button>
    <label class="row" style="margin:0 0 0 auto;gap:.35rem;flex-direction:row;align-items:center">
      <span class="muted" style="font-size:.8rem">Step</span>
      <input type="number" min="5" max="127" bind:value={mouseStep} style="width:68px" />
    </label>
  </div>
</div>
