<script>
  import FolderTree from './FolderTree.svelte';

  let {
    nodes = [],
    openFolders,
    draggingPath = '',
    onToggle,
    onRun,
    onEdit,
    onNewIn,
    onDelete,
    onMove,
    onUploadFiles,
    onDragStart,
    onDragEnd,
  } = $props();

  let overFolder = $state('');

  function handleDragStart(e, path) {
    e.dataTransfer.effectAllowed = 'move';
    e.dataTransfer.setData('text/plain', path);
    onDragStart?.(path);
  }

  function handleDragOver(e, folderPath) {
    e.preventDefault();
    e.stopPropagation();
    const isExternal = e.dataTransfer?.types?.includes('Files');
    e.dataTransfer.dropEffect = isExternal ? 'copy' : 'move';
    if (overFolder !== folderPath) overFolder = folderPath;
  }

  function handleDragLeave(e, folderPath) {
    if (!e.currentTarget.contains(e.relatedTarget) && overFolder === folderPath) {
      overFolder = '';
    }
  }

  function handleDrop(e, folderPath) {
    e.preventDefault();
    e.stopPropagation();
    overFolder = '';
    if (e.dataTransfer?.files?.length > 0) {
      onUploadFiles?.(Array.from(e.dataTransfer.files), folderPath);
      return;
    }
    const src = e.dataTransfer.getData('text/plain') || draggingPath;
    if (src && src !== folderPath) {
      onMove?.(src, folderPath);
    }
  }
</script>

{#each nodes as node (node.path)}
  {#if node.is_dir}
    <details
      class={{ 'tree-folder': true, 'drop-target': overFolder === node.path }}
      open={openFolders.has(node.path)}
      ontoggle={(e) => onToggle(node.path, e.currentTarget.open)}
      ondragover={(e) => handleDragOver(e, node.path)}
      ondragleave={(e) => handleDragLeave(e, node.path)}
      ondrop={(e) => handleDrop(e, node.path)}
    >
      <summary class="tree-row">
        <span class="tree-label">
          <span class="tree-caret">&#9656;</span>&#128193; {node.name}<span class="tree-count">({(node.children || []).length})</span>
        </span>
        <div class="tree-actions">
          <button type="button" class="btn ghost sm" onclick={(e) => { e.preventDefault(); e.stopPropagation(); onNewIn(node.path); }}>+ Script</button>
          <button type="button" class="btn danger sm" onclick={(e) => { e.preventDefault(); e.stopPropagation(); onDelete(node.path); }}>Delete</button>
        </div>
      </summary>
      <div class="tree-children">
        {#if node.children && node.children.length > 0}
          <FolderTree
            nodes={node.children}
            {openFolders}
            {draggingPath}
            {onToggle}
            {onRun}
            {onEdit}
            {onNewIn}
            onDelete={onDelete}
            onMove={onMove}
            onUploadFiles={onUploadFiles}
            onDragStart={onDragStart}
            onDragEnd={onDragEnd}
          />
        {:else}
          <div class="muted" style="font-size:.82rem;padding:.2rem .4rem">Empty folder — drop scripts here</div>
        {/if}
      </div>
    </details>
  {:else}
    <div
      class={{ 'tree-row': true, draggable: true, dragging: draggingPath === node.path }}
      draggable="true"
      ondragstart={(e) => handleDragStart(e, node.path)}
      ondragend={() => { overFolder = ''; onDragEnd?.(); }}
    >
      <span class="tree-label">
        <span class="drag-handle" title="Drag to move into or out of a subfolder">&#8942;&#8942;</span>
        &#128196; {node.name}
      </span>
      <div class="tree-actions">
        <button type="button" class="btn primary sm" onclick={() => onRun(node.path)}>&#9654; Run</button>
        <button type="button" class="btn ghost sm" onclick={() => onEdit(node.path)}>Edit</button>
        <button type="button" class="btn danger sm" onclick={() => onDelete(node.path)}>Delete</button>
      </div>
    </div>
  {/if}
{/each}
