// SPDX-License-Identifier: MIT OR Apache-2.0
(() => {
  const S = @@STATE@@;
  const staticKey = 'icon-review:' + S.rev;
  const prefsKey = 'icon-review-preferences';
  const reloadKey = 'icon-review-reload-view';
  const paletteDraftKey = 'icon-review-palette-draft';

  let filter = 'open', tab = '';
  let fin = new Set(S.final || []);
  let notes = Object.assign({}, S.notes || {});
  let base = { final: [...fin].sort(), notes: Object.assign({}, notes) };

  const cards = [...document.querySelectorAll('.card')];
  const markers = [...document.querySelectorAll('.gm')];
  const query = document.getElementById('q');
  const cnt = document.getElementById('cnt');
  const msg = document.getElementById('msg');
  const empty = document.getElementById('empty');
  const dk = document.getElementById('dk');
  const visionSelect = document.getElementById('vision');
  const rescanBtn = document.getElementById('rescan');
  const expBtn = document.getElementById('exp');

  const paletteTokensEl = document.getElementById('palette-tokens');
  const paletteAllBtn = document.getElementById('palette-all');
  const paletteApplyBtn = document.getElementById('palette-apply');
  const paletteResetBtn = document.getElementById('palette-reset');
  const paletteStatus = document.getElementById('palette-status');

  let dirty = false;
  let saveTimer = null;
  let saves = Promise.resolve(true);
  let palettePaints = {};
  let paletteDirty = false;
  let paletteSaving = false;
  const paletteInputs = new Map();

  function setMsg(text, isError = false) {
    msg.textContent = text;
    msg.classList.toggle('error', isError);
  }

  function setPaletteStatus(text, isError = false) {
    paletteStatus.textContent = text;
    paletteStatus.classList.toggle('error', isError);
  }

  function snapshot() {
    const cleanNotes = {};
    for (const [k, v] of Object.entries(notes)) {
      if (typeof v === 'string' && v.trim()) cleanNotes[k] = v;
    }
    return { final: [...fin].sort(), notes: cleanNotes };
  }

  function snapshotEqual(a, b) {
    return JSON.stringify(a.final) === JSON.stringify(b.final) && JSON.stringify(a.notes) === JSON.stringify(b.notes);
  }

  // Restore static-mode local draft if not serving
  if (!S.serving) {
    try {
      const saved = JSON.parse(localStorage.getItem(staticKey) || 'null');
      if (saved && Array.isArray(saved.final) && saved.notes) {
        fin = new Set(saved.final);
        notes = Object.assign({}, saved.notes);
        base = snapshot();
      }
    } catch (_) {}
  }

  // Inject note popovers into cards
  const textareas = new Map();
  for (const card of cards) {
    const id = card.dataset.id;
    const pop = document.createElement('div');
    pop.className = 'pop';
    const ta = document.createElement('textarea');
    ta.setAttribute('aria-label', 'Notes for ' + id);
    ta.value = notes[id] || '';
    ta.addEventListener('click', (ev) => ev.stopPropagation());
    ta.addEventListener('input', () => {
      if (ta.value.trim()) notes[id] = ta.value;
      else delete notes[id];
      run();
      scheduleSave();
    });
    pop.appendChild(ta);
    card.appendChild(pop);
    textareas.set(id, ta);

    const ck = card.querySelector('.ck');
    if (ck) {
      ck.addEventListener('click', (ev) => {
        ev.stopPropagation();
        if (card.dataset.missing === 'true') return;
        if (fin.has(id)) fin.delete(id);
        else fin.add(id);
        card.classList.remove('open');
        run();
        scheduleSave();
      });
    }

    const nt = card.querySelector('.nt');
    if (nt) {
      nt.addEventListener('click', (ev) => {
        ev.stopPropagation();
        const wasOpen = card.classList.contains('open');
        closePopovers();
        if (!wasOpen) {
          card.classList.add('open');
          ta.focus();
        }
      });
    }
  }

  function closePopovers() {
    for (const c of cards) c.classList.remove('open');
  }

  document.addEventListener('click', () => closePopovers());
  document.addEventListener('keydown', (ev) => {
    if (ev.key === 'Escape') closePopovers();
  });

  function syncFilterButtons() {
    for (const b of document.querySelectorAll('[data-f]')) {
      b.classList.toggle('on', b.dataset.f === filter);
    }
    for (const b of document.querySelectorAll('.chip')) {
      b.classList.toggle('on', (b.dataset.tab || '') === tab);
    }
  }

  function run() {
    const q = (query.value || '').trim().toLowerCase();
    let finals = 0;
    let noted = 0;
    let visible = 0;

    for (const card of cards) {
      const id = card.dataset.id;
      const accepted = fin.has(id);
      const hasNote = Boolean(notes[id] && notes[id].trim());
      if (accepted) finals += 1;
      else if (hasNote) noted += 1;

      card.classList.toggle('final', accepted);
      card.classList.toggle('hasnote', hasNote && !accepted);

      const ck = card.querySelector('.ck');
      if (ck) {
        const label = accepted ? ('Reopen ' + id) : ('Accept ' + id + ' as final');
        ck.title = accepted ? 'Reopen' : 'Accept as final';
        ck.setAttribute('aria-label', label);
      }

      const statusMatch =
        filter === 'all' ||
        (filter === 'open' && !accepted) ||
        (filter === 'notes' && hasNote && !accepted) ||
        (filter === 'final' && accepted);
      const tabMatch = !tab || card.dataset.tab === tab;
      const qMatch = !q || (card.dataset.k || '').includes(q);
      const show = statusMatch && tabMatch && qMatch;
      card.hidden = !show;
      if (show) visible += 1;
    }

    for (const gm of markers) {
      let anyVisible = false;
      let sib = gm.nextElementSibling;
      while (sib && !sib.classList.contains('gm')) {
        if (sib.classList.contains('card') && !sib.hidden) {
          anyVisible = true;
          break;
        }
        sib = sib.nextElementSibling;
      }
      gm.hidden = !anyVisible;
    }

    cnt.textContent = `${finals} final · ${cards.length - finals} open · ${noted} with notes`;
    empty.hidden = visible > 0;
    syncFilterButtons();
  }

  function scheduleSave() {
    dirty = true;
    if (saveTimer) clearTimeout(saveTimer);
    saveTimer = setTimeout(() => {
      saveTimer = null;
      flush();
    }, 250);
  }

  function flush() {
    if (saveTimer) {
      clearTimeout(saveTimer);
      saveTimer = null;
    }
    const snap = snapshot();
    if (!S.serving) {
      try {
        localStorage.setItem(staticKey, JSON.stringify(snap));
      } catch (_) {}
      base = snap;
      dirty = false;
      setMsg('Static preview: saved in browser storage');
      return Promise.resolve(true);
    }

    saves = saves.then(async () => {
      const payload = { base, final: snap.final, notes: snap.notes, rev: S.rev };
      try {
        const resp = await fetch('/api/review', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify(payload),
        });
        const data = await resp.json().catch(() => ({}));
        if (!resp.ok || !data.ok) {
          setMsg(data.error || 'Failed to save review state', true);
          return false;
        }
        base = snap;
        if (snapshotEqual(snapshot(), snap)) dirty = false;
        setMsg('Saved');
        return true;
      } catch (_) {
        setMsg('Review server unavailable', true);
        return false;
      }
    });
    return saves;
  }

  // Filter & view bindings
  for (const b of document.querySelectorAll('[data-f]')) {
    b.addEventListener('click', () => {
      filter = b.dataset.f;
      run();
    });
  }
  for (const b of document.querySelectorAll('.chip')) {
    b.addEventListener('click', () => {
      tab = b.dataset.tab || '';
      run();
    });
  }
  query.addEventListener('input', () => run());

  function savePrefs() {
    const activeSz = document.querySelector('.sz.on');
    const prefs = {
      dark: document.body.classList.contains('dark'),
      vision: visionSelect.value,
      size: activeSz ? activeSz.dataset.s : '48',
    };
    try {
      localStorage.setItem(prefsKey, JSON.stringify(prefs));
    } catch (_) {}
  }

  function applySize(sz) {
    const valid = ['16', '24', '48', '64'].includes(String(sz)) ? String(sz) : '48';
    document.documentElement.style.setProperty('--sz', valid + 'px');
    document.body.classList.toggle('small', Number(valid) <= 24);
    for (const b of document.querySelectorAll('.sz')) {
      b.classList.toggle('on', b.dataset.s === valid);
    }
  }

  dk.addEventListener('click', () => {
    const on = document.body.classList.toggle('dark');
    dk.classList.toggle('on', on);
    savePrefs();
  });

  for (const b of document.querySelectorAll('.sz')) {
    b.addEventListener('click', () => {
      applySize(b.dataset.s);
      savePrefs();
    });
  }

  visionSelect.addEventListener('change', () => {
    document.body.dataset.vision = visionSelect.value;
    savePrefs();
  });

  // Restore saved display preferences only (never filter/tab/query)
  try {
    const prefs = JSON.parse(localStorage.getItem(prefsKey) || 'null');
    if (prefs) {
      if (prefs.dark) {
        document.body.classList.add('dark');
        dk.classList.add('on');
      }
      if (prefs.vision && ['off', 'red-green', 'blue-yellow'].includes(prefs.vision)) {
        visionSelect.value = prefs.vision;
        document.body.dataset.vision = prefs.vision;
      }
      if (prefs.size) applySize(prefs.size);
    }
  } catch (_) {}

  // Restore ephemeral reload view once
  try {
    const reloadView = JSON.parse(sessionStorage.getItem(reloadKey) || 'null');
    if (reloadView) {
      sessionStorage.removeItem(reloadKey);
      if (reloadView.filter) filter = reloadView.filter;
      if (typeof reloadView.tab === 'string') tab = reloadView.tab;
      if (typeof reloadView.q === 'string') query.value = reloadView.q;
      if (typeof reloadView.y === 'number') requestAnimationFrame(() => window.scrollTo(0, reloadView.y));
    }
  } catch (_) {}

  // Export button
  expBtn.addEventListener('click', async () => {
    if (dirty || saveTimer) {
      const ok = await flush();
      if (!ok) return;
    }
    const snap = snapshot();
    if (!S.serving) {
      const finalObj = {};
      for (const id of snap.final) finalObj[id] = (S.hashes && S.hashes[id]) || '';
      const blob = new Blob([JSON.stringify({ version: 1, final: finalObj, notes: snap.notes }, null, 1) + '\n'], { type: 'application/json' });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = 'review.json';
      a.click();
      URL.revokeObjectURL(url);
      setMsg('Downloaded review.json');
      return;
    }
    await saves;
    try {
      const resp = await fetch('/api/export', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ base, final: snap.final, notes: snap.notes, rev: S.rev }),
      });
      const data = await resp.json().catch(() => ({}));
      if (!resp.ok || !data.ok) {
        setMsg(data.error || 'Export failed', true);
        return;
      }
      base = snap;
      dirty = false;
      if (data.sent > 0) {
        setMsg(`Queued ${data.sent} note(s) in the local review inbox`);
      } else {
        setMsg('No open notes to export');
      }
    } catch (_) {
      setMsg('Review server unavailable', true);
    }
  });

  // Rescan button
  rescanBtn.addEventListener('click', async () => {
    if (dirty || saveTimer) {
      const ok = await flush();
      if (!ok) return;
    }
    location.reload();
  });

  // Palette live preview editor
  function cssVarName(id, theme) {
    return '--icon-palette-' + id.replaceAll('.', '-') + '-' + theme;
  }

  function paletteChanges() {
    const changes = {};
    const toks = (S.palette && S.palette.tokens) || [];
    for (const tok of toks) {
      if (tok.linked || tok.knockout) continue;
      const cur = palettePaints[tok.id];
      if (!cur) continue;
      if (cur.light.toLowerCase() !== tok.light.toLowerCase() || cur.dark.toLowerCase() !== tok.dark.toLowerCase()) {
        changes[tok.id] = { light: cur.light.toLowerCase(), dark: cur.dark.toLowerCase() };
      }
    }
    return changes;
  }

  function syncPaletteUI() {
    const toks = (S.palette && S.palette.tokens) || [];
    for (const tok of toks) {
      if (tok.knockout) continue;
      const srcId = tok.linked || tok.id;
      const paint = palettePaints[srcId] || { light: tok.light, dark: tok.dark };
      if (!tok.linked) {
        document.documentElement.style.setProperty(cssVarName(tok.id, 'light'), paint.light);
        document.documentElement.style.setProperty(cssVarName(tok.id, 'dark'), paint.dark);
      }
      const pair = paletteInputs.get(tok.id);
      if (pair) {
        pair.light.value = paint.light;
        pair.dark.value = paint.dark;
      }
    }
    const changes = paletteChanges();
    paletteDirty = Object.keys(changes).length > 0;
    document.body.classList.toggle('palette-preview', paletteDirty);
    paletteApplyBtn.disabled = !paletteDirty || paletteSaving;
    paletteResetBtn.disabled = !paletteDirty || paletteSaving;
    try {
      if (paletteDirty && S.palette) {
        sessionStorage.setItem(paletteDraftKey, JSON.stringify({ revision: S.palette.revision, changes }));
      } else {
        sessionStorage.removeItem(paletteDraftKey);
      }
    } catch (_) {}
  }

  function initPaletteEditor() {
    const toks = (S.palette && S.palette.tokens) || [];
    paletteTokensEl.textContent = '';
    paletteInputs.clear();
    palettePaints = {};
    for (const tok of toks) {
      if (!tok.linked && !tok.knockout) {
        palettePaints[tok.id] = { light: tok.light, dark: tok.dark };
      }
    }
    try {
      const draft = JSON.parse(sessionStorage.getItem(paletteDraftKey) || 'null');
      if (draft && S.palette && draft.revision === S.palette.revision && draft.changes) {
        for (const [id, pair] of Object.entries(draft.changes)) {
          if (palettePaints[id] && pair && pair.light && pair.dark) {
            palettePaints[id] = { light: pair.light, dark: pair.dark };
          }
        }
      }
    } catch (_) {}

    for (const tok of toks) {
      const row = document.createElement('div');
      row.className = 'palette-token';
      if (tok.knockout) {
        for (const _theme of ['light', 'dark']) {
          const dot = document.createElement('span');
          dot.className = 'palette-knockout';
          dot.title = 'Transparent knockout';
          row.appendChild(dot);
        }
      } else {
        const pair = {};
        for (const theme of ['light', 'dark']) {
          const input = document.createElement('input');
          input.type = 'color';
          input.value = tok[theme];
          input.disabled = Boolean(tok.linked);
          input.title = `${tok.name} (${theme})`;
          input.setAttribute('aria-label', `${tok.name} ${theme}`);
          input.oninput = () => {
            if (!palettePaints[tok.id]) return;
            palettePaints[tok.id][theme] = input.value;
            syncPaletteUI();
            setPaletteStatus('Previewing unsaved palette changes');
          };
          row.appendChild(input);
          pair[theme] = input;
        }
        paletteInputs.set(tok.id, pair);
      }
      const label = document.createElement('span');
      label.className = 'label';
      label.textContent = tok.linked ? (tok.name + ' \u2197') : tok.name;
      label.title = tok.id;
      row.appendChild(label);
      paletteTokensEl.appendChild(row);
    }
    syncPaletteUI();
  }

  paletteAllBtn.addEventListener('click', () => {
    filter = 'all';
    tab = '';
    query.value = '';
    run();
  });

  paletteResetBtn.addEventListener('click', () => {
    const toks = (S.palette && S.palette.tokens) || [];
    for (const tok of toks) {
      if (!tok.linked && !tok.knockout) {
        palettePaints[tok.id] = { light: tok.light, dark: tok.dark };
      }
    }
    syncPaletteUI();
    setPaletteStatus('Preview reset');
  });

  paletteApplyBtn.addEventListener('click', async () => {
    if (!paletteDirty || paletteSaving) return;
    if (dirty || saveTimer) {
      const ok = await flush();
      if (!ok) return;
    }
    if (!S.serving) {
      setPaletteStatus('Preview only in static HTML; run --serve to save palette.toml');
      return;
    }
    const changes = paletteChanges();
    paletteSaving = true;
    syncPaletteUI();
    try {
      const resp = await fetch('/api/palette', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ revision: S.palette.revision, changes }),
      });
      const data = await resp.json().catch(() => ({}));
      if (!resp.ok || !data.ok) {
        setPaletteStatus(data.error || 'Failed to save palette', true);
      } else {
        S.palette = { revision: data.revision, tokens: data.tokens };
        for (const tok of data.tokens) {
          if (!tok.linked && !tok.knockout) palettePaints[tok.id] = { light: tok.light, dark: tok.dark };
        }
        setPaletteStatus('Palette saved to palette.toml');
      }
    } catch (_) {
      setPaletteStatus('Review server unavailable', true);
    } finally {
      paletteSaving = false;
      syncPaletteUI();
    }
  });

  // Live polling when served
  if (S.serving) {
    setInterval(async () => {
      if (dirty || paletteDirty || paletteSaving) return;
      if (document.activeElement && document.activeElement.tagName === 'TEXTAREA') return;
      try {
        const resp = await fetch('/api/review', { cache: 'no-store' });
        if (!resp.ok) return;
        const current = await resp.json();
        if (current.rev && current.rev !== S.rev) {
          try {
            sessionStorage.setItem(reloadKey, JSON.stringify({ filter, tab, q: query.value, y: window.scrollY }));
          } catch (_) {}
          location.reload();
          return;
        }
        const incoming = { final: [...(current.final || [])].sort(), notes: Object.assign({}, current.notes || {}) };
        if (!snapshotEqual(incoming, base)) {
          fin = new Set(incoming.final);
          notes = Object.assign({}, incoming.notes);
          base = incoming;
          for (const [id, ta] of textareas.entries()) {
            ta.value = notes[id] || '';
          }
          run();
        }
      } catch (_) {
        setMsg('Review server unavailable', true);
      }
    }, 3000);
  }

  initPaletteEditor();
  run();
})();
