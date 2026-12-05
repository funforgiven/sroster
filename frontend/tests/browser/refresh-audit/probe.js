// Loaded only in the instrumented test build. Requests and sockets use the real, local Axum receiver.
(() => {
  const pause = ms => new Promise(resolve => setTimeout(resolve, ms));
  const nativeFetch = window.fetch;
  const NativeSocket = window.WebSocket;
  const sockets = new Set();
  let phase = 'normal';
  let failures = 0;
  const serverErrors = new Set();
  window.fetch = async (input, options) => {
    const url = new URL(input instanceof Request ? input.url : input, location.href);
    if (url.pathname.startsWith('/api/') && phase !== 'normal') {
      const reject = phase === 'fail';
      await pause(75);
      if (reject) {
        failures++;
        return new Response('{"error":"Temporary fixture interruption"}', {status: 503});
      }
    }
    const response = await nativeFetch.call(window, input, options);
    if (url.origin === location.origin && url.pathname.startsWith('/api/') && response.status >= 500) {
      serverErrors.add('API returned ' + response.status + ': ' + url.pathname);
    }
    return response;
  };
  window.WebSocket = class extends NativeSocket {
    constructor(...args) {
      super(...args);
      sockets.add(this);
      this.addEventListener('close', () => sockets.delete(this));
    }
  };

  function region() { return document.querySelector('main') ?? document.getElementById('root'); }
  function shown(node) { return node.isConnected && node.getBoundingClientRect().height > 0; }
  function description(node) { return node.tagName + ' ' + (node.getAttribute('aria-label') || node.textContent?.trim() || node.id || node.name || node.type || node.className || '').slice(0, 50); }

  function checkOptionAlignment(editor) {
    const groups = [...editor.querySelectorAll('.preference-options')];
    const metrics = editor.querySelector('.summary-metric-options');
    if (groups.length < 3 || (editor.matches('.roster-summary-dialog') && !metrics)) {
      throw Error('Missing preference groups in ' + editor.className);
    }
    const columnsByGroup = [];
    const geometry = {width:Math.round(editor.getBoundingClientRect().width), rows:0, maxCenterOffset:0};
    for (const group of groups) {
      const leftEdges = new Set();
      for (const label of group.querySelectorAll(':scope > label')) {
        const control = label.querySelector('input').getBoundingClientRect();
        const text = document.createTreeWalker(label, NodeFilter.SHOW_TEXT, {
          acceptNode: node => node.textContent.trim() ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_REJECT,
        }).nextNode();
        if (!text) throw Error('Preference label is empty');
        const range = document.createRange();
        range.selectNodeContents(text);
        const lines = range.getClientRects();
        const firstLine = lines[0];
        if (!firstLine) throw Error('Preference caption is not visible: ' + label.textContent.trim());
        const offset = Math.abs(firstLine.top + firstLine.height / 2 - control.top - control.height / 2);
        const gap = firstLine.left - control.right;
        if (offset > 2 || gap < 4 || gap > 16) {
          throw Error('Control and first label line are misaligned: ' + label.textContent.trim());
        }
        geometry.rows++;
        geometry.maxCenterOffset = Math.max(geometry.maxCenterOffset, offset);
        if (group.matches('.pickup-filter-details')) {
          geometry.rareOnly = {caption:text.textContent.trim(), lines:lines.length, gap, centerOffset:offset};
        }
        leftEdges.add(Math.round(control.left));
      }
      if (leftEdges.size) {
        const expected = group === metrics && innerWidth >= 600 ? 2 : 1;
        if (leftEdges.size !== expected) throw Error('Uneven option columns in ' + group.className + ': ' + [...leftEdges].join(', '));
        if (group.matches('.pickup-filter-details')) {
          const parent = group.previousElementSibling;
          const range = document.createRange();
          range.selectNodeContents(parent.lastChild);
          if (Math.abs(range.getClientRects()[0].left - Math.min(...leftEdges)) > 1) {
            throw Error('Rare-only option does not line up with its parent caption');
          }
        } else {
          columnsByGroup.push(Math.min(...leftEdges));
        }
      }
    }
    if (Math.max(...columnsByGroup) - Math.min(...columnsByGroup) > 1 || editor.scrollWidth > editor.clientWidth + 1) {
      throw Error('Preference groups have different insets or overflow their editor');
    }
    return geometry;
  }

  async function settled(client) {
    let quiet = 0;
    for (let n = 0; n < 100; n++) {
      const visible = region()?.innerText.trim() || region()?.querySelector('canvas');
      quiet = visible && !client.isFetching() && client.getQueryCache().getAll().length ? quiet + 1 : 0;
      if (quiet >= 4) return;
      await pause(80);
    }
    throw Error('Page did not settle after loading');
  }

  window.checkRefresh = async test => {
    const client = window.auditClient;
    await settled(client);
    const toggle = document.querySelector('button[aria-controls="dashboard-navigation"]');
    if (test.collapsed && toggle?.getAttribute('aria-expanded') === 'true') {
      toggle.click();
      await settled(client);
    }
    if (test.collapsed && toggle && toggle.getAttribute('aria-expanded') !== 'false') {
      throw Error('Desktop rail did not collapse');
    }
    const controls = 'button:not(:disabled), input:not(:disabled), select:not(:disabled), textarea:not(:disabled)';
    let chosen;
    if (test.choice !== undefined) {
      chosen = region().querySelectorAll('.segmented button[aria-pressed]')[test.choice];
      if (!chosen) throw Error('Filter choice missing');
      chosen.click();
      await settled(client);
    }
    if (test.path.includes('panel=inventory&tab=carried')) {
      const pages = region().querySelectorAll('.sro-bag-pages button');
      if (pages.length !== 3) throw Error('Synthetic 96-slot bag must have three pages');
      chosen = pages[2];
      chosen.click();
      await settled(client);
    }
    if (test.openViewer) {
      const open = region().querySelector('.world3d-consent .actions button');
      // All fixture browsers share this owner. Another viewport may have already granted region consent.
      if (open) {
        open.click();
        await settled(client);
      }
      if (!region().querySelector('canvas')) throw Error('Consented viewer did not mount');
    }
    let editor, edited;
    const layout = {};
    if (test.editor) {
      const summary = test.editor === 'summary';
      if (test.locale && document.documentElement.lang !== test.locale) throw Error('Wrong dashboard language: ' + document.documentElement.lang);
      // The console is a lazy route panel. Its module may still be mounting after queries settle.
      let trigger;
      for (let count = 0; count < 100; count++) {
        trigger = region().querySelector(summary
          ? ':is(.roster-actions,.roster-tables) .segmented + button[aria-haspopup="dialog"]'
          : '.console-card-head button[aria-haspopup="dialog"]');
        if (trigger && !trigger.disabled && shown(trigger)) break;
        await pause(50);
      }
      if (!trigger || trigger.disabled || !shown(trigger)) throw Error('Settings trigger unavailable: ' + test.editor);
      trigger.scrollIntoView({block:'center'});
      trigger.click();
      await settled(client);
      editor = document.querySelector(summary ? '.roster-summary-dialog' : '.console-popover-popup');
      edited = editor?.querySelector('input[type=checkbox]');
      if (!edited || edited.disabled) throw Error('Editor has no available settings: ' + test.editor);
      edited.click();
      if (summary) {
        const filter = editor.querySelector('input[type=radio][value="pick_filter"]');
        if (!filter) throw Error('Native pickup filter unavailable');
        filter.click();
        await settled(client);
        if (!editor.querySelector('.pickup-filter-details input')) throw Error('Rare-only option is missing');
        layout.pickFilter = checkOptionAlignment(editor);
        const selected = editor.querySelector('input[type=radio][value="selected"]');
        if (!selected) throw Error('Selected-item mode unavailable');
        selected.click();
        await settled(client);
        if (!editor.querySelector('input[type=search]')) throw Error('Selected-item picker did not open');
      }
    }
    const content = region();
    const message = content.innerText.trim();
    if ((!test.guest && message.includes('Sign in to see your characters')) || message.includes('This page could not load'))
      throw Error('Unexpected initial page: ' + message.slice(0,100));
    const watched = [...content.querySelectorAll('h1,h2,h3,.panel,.data-card,.sro-bag-grid,canvas,[role=tabpanel],' + controls),
      ...(editor ? [editor, ...editor.querySelectorAll(controls)] : [])].filter(shown);
    const labels = new Map(watched.map(node => {
      const group = node.closest('.sro-count-row,.sro-slot,.panel,[role=tabpanel]');
      return [node, description(node) + (group && group !== node ? ' in ' + group.className : '')];
    }));
    const focus = edited ?? chosen ?? [...content.querySelectorAll(controls)].find(shown);
    const draftChecked = edited?.checked;
    focus?.focus({preventScroll:true});
    const heading = content.querySelector('h1') ?? content.querySelector('h2');
    const page = () => heading ? heading.getBoundingClientRect().top + window.scrollY : 0;
    const initial = page();
    const start = focus?.getBoundingClientRect();
    const position = start && start.bottom>0 && start.top<innerHeight
      ? [start.left + scrollX, start.top + scrollY] : null;
    const errors = new Set();
    if (editor) layout.options = checkOptionAlignment(editor);
    function check() {
      if (content !== region()) errors.add('Page root replaced');
      if (focus && document.activeElement !== focus) errors.add('Focus lost: ' + description(focus));
      if (position && focus?.isConnected) {
        const now = focus.getBoundingClientRect();
        const dx = Math.round(now.left + scrollX - position[0]);
        const dy = Math.round(now.top + scrollY - position[1]);
        if (Math.abs(dx)>1 || Math.abs(dy)>1) errors.add('Focused control moved ' + dx + ',' + dy + 'px: ' + description(focus));
      }
      if (chosen && chosen.getAttribute('aria-pressed') !== 'true') errors.add('Selected filter changed');
      if (edited && edited.checked !== draftChecked) errors.add('Unsaved preference changed');
      for (const node of watched) if (!shown(node)) errors.add('Disappeared during ' + phase + ': ' + labels.get(node));
      if (Math.abs(page() - initial) > 1) errors.add('Heading shifted ' + Math.round(page() - initial) + 'px');
      if (document.documentElement.scrollWidth > document.documentElement.clientWidth + 1) errors.add('Horizontal overflow');
    }
    const observer = new MutationObserver(check);
    observer.observe(content, {childList:true, subtree:true});
    if (editor) observer.observe(editor, {childList:true, subtree:true});
    const timer = setInterval(check, 20);
    async function generation() { return (await (await nativeFetch('/__audit/generation', {cache:'no-store'})).text()).trim(); }
    try {
      let previous = await generation();
      for (let turn = 0; turn < (test.generations ?? 1); turn++) {
        let current = previous;
        const deadline = performance.now() + 10000;
        while ((!current || current === previous) && performance.now() < deadline) {
          await pause(80);
          current = await generation();
        }
        if (!current || current===previous) {
          errors.add('No new publisher generation during observation');
          break;
        }
        previous = current;
      }
      await pause(100);
      check();
      phase = 'fail';
      for (const socket of sockets) if (socket.readyState < 2) socket.close();
      await client.invalidateQueries();
      await pause(130);
      check();
      phase = 'delay';
      await client.invalidateQueries();
      await pause(130);
      check();
    } finally {
      phase = 'normal';
      observer.disconnect();
      clearInterval(timer);
    }
    return {errors:[...errors, ...serverErrors], heading:heading?.textContent ?? message.slice(0, 55),
      ...(test.locale ? {viewport:[innerWidth,innerHeight], layout} : {}),
      controls:watched.length, failedReads:failures, dark:matchMedia('(prefers-color-scheme: dark)').matches, rail:toggle?.getAttribute('aria-expanded')};
  };
})();
