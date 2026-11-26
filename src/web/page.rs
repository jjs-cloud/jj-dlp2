//! The embedded web page and its manifest.

pub const MANIFEST_JSON: &str = r##"{"name":"jj-dlp","short_name":"jj-dlp","display":"standalone","background_color":"#111111","theme_color":"#111111","start_url":"/"}"##;

pub const INDEX_HTML: &str = r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
<title>jj-dlp</title>
<link rel="manifest" href="/manifest.json">
<meta name="apple-mobile-web-app-capable" content="yes">
<meta name="apple-mobile-web-app-title" content="jj-dlp">
<style>
  :root { color-scheme: dark; }
  body { font-family: -apple-system, system-ui, sans-serif; background:#111; color:#eee;
         margin:0; padding:16px; padding-bottom:calc(16px + env(safe-area-inset-bottom)); }
  h1 { font-size:1.1rem; opacity:.7; margin:0 0 12px; }
  .site { margin-bottom:20px; }
  .site h2 { font-size:0.95rem; opacity:.8; border-bottom:1px solid #333; padding-bottom:4px; }
  .streamer { display:flex; align-items:center; gap:8px; padding:6px 2px; font-size:0.95rem; }
  .streamer.off .name { opacity:.5; }
  .dot { width:10px; height:10px; border-radius:50%; background:#444; flex:none; }
  .dot.live { background:#e5a000; }
  .dot.rec { background:#e33; }
  .name { flex:1; overflow:hidden; text-overflow:ellipsis; }
  .dur { opacity:.6; font-variant-numeric:tabular-nums; font-size:0.85rem; }
  .actions { display:flex; gap:6px; flex:none; }
  .btn { font-size:0.78rem; padding:4px 9px; border-radius:6px; border:1px solid #444;
         background:#1c1c1c; color:#ddd; }
  .btn:active { background:#2a2a2a; }
  .btn:disabled { opacity:.4; }
  .btn-danger { border-color:#5c2222; color:#e88; }
  .btn-primary { border-color:#3a5c22; color:#9e8; }
  .add-row { display:flex; gap:6px; margin-bottom:6px; }
  .add-row select, .add-row input { font-size:16px; padding:6px 8px; border-radius:6px;
         border:1px solid #444; background:#1a1a1a; color:#eee; min-width:0; }
  .add-row select { flex:0 1 38%; }
  .add-row input { flex:1; }
  .msg { font-size:0.78rem; margin-bottom:14px; min-height:1em; }
  .msg.err { color:#e77; }
  .msg.ok { color:#8c8; }
  .empty { opacity:.6; font-size:0.9rem; }
  .log { margin-top:8px; font-size:0.75rem; opacity:.6; height:220px; overflow-y:auto;
         white-space:pre-wrap; word-break:break-word; font-family:ui-monospace, monospace;
         border-top:1px solid #333; padding-top:6px; }
  .stale { color:#e33; }
  @media (min-width: 641px) {
    body { max-width: 760px; margin: 0 auto; }
  }
</style>
</head>
<body>
<h1 id="status">jj-dlp — connecting…</h1>
<div class="add-row">
  <select id="site" aria-label="Site"></select>
  <input id="user" type="text" placeholder="add streamer…" autocapitalize="none" autocorrect="off" spellcheck="false">
  <button id="add" class="btn btn-primary">Add</button>
</div>
<div id="msg" class="msg"></div>
<div id="sites"></div>
<div id="log" class="log"></div>
<script>
const $ = (id) => document.getElementById(id);

async function post(body) {
  try {
    const res = await fetch('/api/streamer', {
      method: 'POST',
      headers: {'Content-Type': 'application/json'},
      body: JSON.stringify(body),
    });
    const data = await res.json().catch(() => ({}));
    if (!res.ok || !data.ok) throw new Error(data.error || ('HTTP ' + res.status));
    return {ok: true, message: data.message || ''};
  } catch (e) {
    return {ok: false, message: String(e.message || e)};
  }
}

let flashTimer = null;
function flash(text, ok) {
  const m = $('msg');
  m.textContent = text;
  m.className = 'msg ' + (ok ? 'ok' : 'err');
  clearTimeout(flashTimer);
  flashTimer = setTimeout(() => { m.textContent = ''; m.className = 'msg'; }, 8000);
}

function fmtDur(s) {
  const m = Math.floor(s / 60);
  return m >= 60 ? Math.floor(m / 60) + 'h ' + (m % 60) + 'm' : m + 'm';
}

function fillSites(list) {
  const sel = $('site');
  const opts = list.filter((s) => s.can_add);
  const sig = opts.map((s) => s.id + ':' + s.name).join('|');
  if (sel.dataset.sig === sig) return;
  sel.dataset.sig = sig;
  const prev = sel.value;
  sel.innerHTML = '';
  for (const s of opts) {
    const o = document.createElement('option');
    o.value = s.id;
    o.textContent = s.name;
    sel.appendChild(o);
  }
  if (prev && opts.some((s) => String(s.id) === prev)) sel.value = prev;
}

async function act(btn, body) {
  btn.disabled = true;
  const r = await post(body);
  flash(r.message, r.ok);
  btn.disabled = false;
  setTimeout(refresh, 300);
}

function renderSites(list) {
  const root = $('sites');
  const scrollX = window.scrollX, scrollY = window.scrollY;
  root.innerHTML = '';
  if (!list.length) {
    const d = document.createElement('div');
    d.className = 'empty';
    d.textContent = 'No sites yet. Add one in the app.';
    root.appendChild(d);
  }
  for (const site of list) {
    const div = document.createElement('div');
    div.className = 'site';
    const h2 = document.createElement('h2');
    h2.textContent = site.name;
    div.appendChild(h2);
    for (const s of site.streamers) {
      const row = document.createElement('div');
      row.className = 'streamer' + (s.disabled ? ' off' : '');
      const dot = document.createElement('div');
      dot.className = 'dot' + (s.recording ? ' rec' : (s.live ? ' live' : ''));
      const name = document.createElement('div');
      name.className = 'name';
      name.textContent = s.name + (s.disabled ? ' (disabled)' : '');
      const dur = document.createElement('div');
      dur.className = 'dur';
      if (s.duration_s != null) dur.textContent = fmtDur(s.duration_s);
      const actions = document.createElement('div');
      actions.className = 'actions';
      const toggle = document.createElement('button');
      toggle.className = 'btn' + (s.disabled ? ' btn-primary' : '');
      toggle.textContent = s.disabled ? 'Enable' : 'Disable';
      toggle.onclick = () => act(toggle, {action: s.disabled ? 'enable' : 'disable', streamer_id: s.id});
      const remove = document.createElement('button');
      remove.className = 'btn btn-danger';
      remove.textContent = 'Remove';
      remove.onclick = () => {
        if (confirm('Remove ' + s.name + '? This deletes it from the list.')) {
          act(remove, {action: 'remove', streamer_id: s.id});
        }
      };
      actions.append(toggle, remove);
      row.append(dot, name, dur, actions);
      div.appendChild(row);
    }
    root.appendChild(div);
  }
  window.scrollTo(scrollX, scrollY);
}

function renderLog(lines) {
  const el = $('log');
  const pinned = el.scrollHeight - el.scrollTop - el.clientHeight <= 4;
  const prevFromBottom = el.scrollHeight - el.scrollTop - el.clientHeight;
  el.textContent = lines.join('\n');
  el.scrollTop = pinned ? el.scrollHeight : Math.max(0, el.scrollHeight - el.clientHeight - prevFromBottom);
}

async function refresh() {
  try {
    const res = await fetch('/api/status', {cache: 'no-store'});
    if (!res.ok) throw new Error(res.status);
    const data = await res.json();
    $('status').textContent = 'jj-dlp — updated ' + new Date(data.generated_at * 1000).toLocaleTimeString();
    $('status').classList.remove('stale');
    fillSites(data.sites);
    renderSites(data.sites);
    renderLog(data.log);
  } catch (e) {
    $('status').textContent = 'jj-dlp — connection lost, retrying…';
    $('status').classList.add('stale');
  }
}

async function doAdd() {
  const username = $('user').value.trim();
  const site = Number($('site').value);
  if (!username || !site) return;
  const btn = $('add');
  btn.disabled = true;
  const r = await post({action: 'add', site_id: site, username: username});
  flash(r.message, r.ok);
  if (r.ok) $('user').value = '';
  btn.disabled = false;
  setTimeout(refresh, 300);
}

$('add').onclick = doAdd;
$('user').addEventListener('keydown', (e) => { if (e.key === 'Enter') doAdd(); });
refresh();
setInterval(refresh, 5000);
</script>
</body>
</html>
"##;
