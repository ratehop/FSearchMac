/* FSearch Mac - frontend logic */
const invoke = window.__TAURI__.core.invoke;

const ROW_H = 20;
const OVERSCAN = 12;
const BLOCK = 120;
const MAX_SCROLL_H = 15000000;

const qEl = document.getElementById('q');
const bodyEl = document.getElementById('body');
const spacerEl = document.getElementById('spacer');
const rowsEl = document.getElementById('rows');
const statusLeft = document.getElementById('status-left');
const statusRight = document.getElementById('status-right');
const ctxMenu = document.getElementById('ctxmenu');
const menuPop = document.getElementById('menupop');
const headerEl = document.getElementById('header');
const filterBtn = document.getElementById('filterbtn');
const filterLabel = document.getElementById('filterlabel');
const filterPop = document.getElementById('filterpop');
const dropOverlay = document.getElementById('dropoverlay');
const volBtn = document.getElementById('volbtn');
const volLabel = document.getElementById('vollabel');
const volPop = document.getElementById('volpop');
const cleanBtn = document.getElementById('cleanbtn');
const cleanLabel = document.getElementById('cleanlabel');

/* ------------------------- i18n ------------------------- */

const I18N = {
  en: {
    menus: { file: 'File', edit: 'Edit', view: 'View', search: 'Search', tools: 'Tools', help: 'Help' },
    placeholder: 'Search',
    cols: { name: 'Name', path: 'Path', size: 'Size', mtime: 'Date modified' },
    objects: (n) => (n === 1 ? '1 object' : fmtNum(n) + ' objects'),
    scanning: (roots) => 'Scanning ' + roots.join(', ') + ' ...',
    bytes: (n) => fmtNum(n) + ' bytes',
    filterTitle: 'Filter',
    cleanOn: 'Shield',
    cleanOff: 'Shield',
    cleanTitleOn: 'Shield is ON: hiding system / cache / junk / dev intermediate files (click to show everything)',
    cleanTitleOff: 'Shield is OFF: showing all files (click to hide system / cache / junk files)',
    cleanMenu: 'Hide system / cache / junk files',
    ctx: { open: 'Open', openPath: 'Open Path', copyFull: 'Copy Full Path', copyName: 'Copy Name', copyPath: 'Copy Path' },
    fileMenu: { rescan: 'Rescan All', exit: 'Exit' },
    editMenu: { copyFull: 'Copy Full Path' },
    viewMenu: { refresh: 'Refresh', language: 'Language' },
    toolsMenu: { settings: 'Settings…', showControls: 'Show search-bar buttons (Location / Filter / Shield)' },
    settings: {
      title: 'Settings',
      permTitle: 'Permissions',
      permDesc: {
        fda: ['Full Disk Access', 'Used to index protected folders (Mail, Messages, Safari, app data…). Restart the app after enabling it.'],
        desktop: ['Desktop folder', 'Allow reading files on the Desktop'],
        documents: ['Documents folder', 'Allow reading files in Documents'],
        downloads: ['Downloads folder', 'Allow reading files in Downloads'],
      },
      ok: 'Allowed',
      denied: 'Not allowed',
      na: 'Not present',
      grant: 'Open System Settings',
      request: 'Allow…',
      note: 'If a folder was denied, click "Allow…" to trigger the system prompt, or enable FSearch Mac in System Settings → Privacy & Security. Full Disk Access takes effect after restarting the app.',
      indexTitle: 'Index',
      indexDir: 'Snapshot folder: ~/Library/Application Support/FSearchMac',
      recheck: 'Check again',
      rescan: 'Rescan all',
      restart: 'Restart app',
      close: 'Close',
    },
    searchMenu: { matchCase: 'Match Case (case:)' },
    helpMenu: { about: 'About FSearch Mac' },
    about: {
      v1: 'Version 0.4.1',
      dev: 'Developer: ratehop',
      ghLabel: 'GitHub: ',
      ghUrl: 'https://github.com/ratehop/FSearchMac',
      ghText: 'github.com/ratehop/FSearchMac',
      lic: 'FSearch Mac is open-source software released under the MIT License. Free to use, modify and redistribute.',
      ok: 'OK',
    },
    dropHint: 'Drop to limit the search to this folder / disk',
    locTitle: 'Location',
    locAll: 'All locations',
    locThisMac: 'Macintosh HD',
    langName: { zh: '简体中文', en: 'English' },
    scanTitle: 'Building search index…',
    scanHint: 'The index is created once per disk and reused on every launch. This window closes automatically when it is ready.',
    scanEta: (eta) => `about ${eta} left`,
    scanEtaUnknown: 'estimating…',
    scanBg: 'Continue in background',
    volReady: (name, n) => `New disk "${name}" is ready — ${n} objects indexed`,
    volFailed: (name) => `Could not load disk "${name}"`,
    volView: 'Show',
    scanSlowNtfs: (names) =>
      `${names}: mounted read-only (Nigate not active), so $MFT is unavailable and folders must be walked one by one — this can take a while. Remount it read-write with Nigate and restart the app for fast indexing (~30 s).`,
    scannedN: (n) => `${n} objects indexed`,
  },
  zh: {
    menus: { file: '文件', edit: '编辑', view: '视图', search: '搜索', tools: '工具', help: '帮助' },
    placeholder: '搜索',
    cols: { name: '名称', path: '路径', size: '大小', mtime: '修改日期' },
    objects: (n) => fmtNum(n) + ' 个对象',
    scanning: (roots) => '正在扫描 ' + roots.join('、') + ' …',
    bytes: (n) => fmtNum(n) + ' 字节',
    filterTitle: '筛选',
    cleanOn: '屏蔽',
    cleanOff: '屏蔽',
    cleanTitleOn: '屏蔽已开启：隐藏系统 / 缓存 / 碎片 / 开发中间文件（点击显示全部）',
    cleanTitleOff: '屏蔽已关闭：显示全部文件（点击隐藏系统 / 缓存 / 碎片文件）',
    cleanMenu: '屏蔽系统与缓存文件',
    ctx: { open: '打开', openPath: '打开所在位置', copyFull: '复制完整路径', copyName: '复制名称', copyPath: '复制路径' },
    fileMenu: { rescan: '重新扫描全部', exit: '退出' },
    editMenu: { copyFull: '复制完整路径' },
    viewMenu: { refresh: '刷新', language: '语言' },
    toolsMenu: { settings: '设置…', showControls: '显示搜索栏右侧按钮（位置 / 筛选 / 屏蔽）' },
    settings: {
      title: '设置',
      permTitle: '权限',
      permDesc: {
        fda: ['完全磁盘访问权限', '用于索引受保护的目录（邮件、信息、Safari、应用数据等）。开启后需重启应用生效。'],
        desktop: ['桌面文件夹', '允许读取桌面上的文件'],
        documents: ['文稿文件夹', '允许读取文稿中的文件'],
        downloads: ['下载文件夹', '允许读取下载中的文件'],
      },
      ok: '已授权',
      denied: '未授权',
      na: '不存在',
      grant: '打开系统设置',
      request: '请求访问',
      note: '若文件夹被拒绝，可点“请求访问”触发系统弹窗，或到 系统设置 → 隐私与安全性 中打开 FSearch Mac 的开关；完全磁盘访问权限需重启应用后生效。',
      indexTitle: '索引',
      indexDir: '索引缓存位置：~/Library/Application Support/FSearchMac',
      recheck: '重新检测',
      rescan: '重新扫描全部',
      restart: '重启应用',
      close: '关闭',
    },
    searchMenu: { matchCase: '区分大小写 (case:)' },
    helpMenu: { about: '关于 FSearch Mac' },
    about: {
      v1: '版本 0.4.1',
      dev: '开发者：ratehop',
      ghLabel: 'GitHub 主页：',
      ghUrl: 'https://github.com/ratehop/FSearchMac',
      ghText: 'github.com/ratehop/FSearchMac',
      lic: '本软件为开源软件，基于 MIT 许可证发布，可自由使用、修改与分发。',
      ok: '确定',
    },
    dropHint: '松开鼠标：把搜索范围限定到此文件夹 / 磁盘',
    locTitle: '位置',
    locAll: '全部位置',
    locThisMac: 'Macintosh HD',
    langName: { zh: '简体中文', en: 'English' },
    scanTitle: '正在创建搜索引导…',
    scanHint: '每块磁盘首次检索前需要建立一次索引，之后每次启动直接读取。完成后此窗口会自动关闭。',
    scanEta: (eta) => `预计还需 ${eta}`,
    scanEtaUnknown: '正在估算剩余时间…',
    scanBg: '在后台继续',
    volReady: (name, n) => `新磁盘「${name}」已加载完成，共 ${n} 个对象`,
    volFailed: (name) => `磁盘「${name}」加载失败`,
    volView: '查看',
    scanSlowNtfs: (names) =>
      `${names} 当前以只读方式挂载（未启用 Nigate），系统驱动隐藏了 $MFT，只能逐目录扫描，可能较慢。用 Nigate 以读写方式挂载后重启应用即可快速建索引（约 30 秒）。`,
    scannedN: (n) => `已索引 ${n} 个对象`,
  },
};

let LANG = localStorage.getItem('ev.lang') || ((navigator.language || '').toLowerCase().startsWith('zh') ? 'zh' : 'en');
function L() {
  return I18N[LANG] || I18N.en;
}

const FILTERS = [
  { key: '', zh: '全部', en: 'All' },
  { key: 'video', zh: '视频', en: 'Video' },
  { key: 'audio', zh: '音频', en: 'Audio' },
  { key: 'image', zh: '图片', en: 'Picture' },
  { key: 'doc', zh: '文档', en: 'Document' },
  { key: 'archive', zh: '压缩包', en: 'Compressed' },
  { key: 'program', zh: '程序', en: 'Executable' },
  { key: 'folder', zh: '文件夹', en: 'Folder' },
];
function filterLabelOf(f) {
  return LANG === 'zh' ? f.zh : f.en;
}
function filterSubOf(f) {
  return LANG === 'zh' ? f.en : f.zh;
}

const state = {
  query: '',
  sort: 'name',
  desc: false,
  total: 0,
  selected: -1,
  elapsed: 0,
  blocks: new Map(),
  pending: new Set(),
  seq: 0,
  changeSeq: -1,
  volumes: [],
  scanning: false,
  wasScanning: false,
  scanModalDismissed: false,
  rootsKey: '',
  filter: '',
  clean: localStorage.getItem('ev.clean') !== '0',
  showControls: localStorage.getItem('ev.controls') !== '0',
  refreshing: false,
  lastInputAt: 0,
  lastRefreshAt: 0,
  lastScrollAt: 0,
};

let lastHtml = '';
let qlOpen = false;
let qlPath = null;

/* ------------------------- helpers ------------------------- */

function esc(s) {
  return String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
}
function fmtNum(n) {
  return Number(n).toLocaleString('en-US');
}
function pad2(n) {
  return n < 10 ? '0' + n : '' + n;
}
function fmtTime(t) {
  if (!t) return '';
  const d = new Date(t * 1000);
  if (isNaN(d.getTime())) return '';
  return `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())} ${pad2(d.getHours())}:${pad2(d.getMinutes())}`;
}
function parentOf(p) {
  const i = p.lastIndexOf('/');
  return i <= 0 ? '/' : p.slice(0, i);
}
function iconSvg(isDir) {
  if (isDir) {
    return '<svg viewBox="0 0 16 16"><path d="M1.5 3.5h4.2l1.3 1.5h7.5v7.5h-13z" fill="#f7c948" stroke="#c79a1e" stroke-width="1"/><path d="M1.5 5.5h13" stroke="#c79a1e" stroke-width="0.8"/></svg>';
  }
  return '<svg viewBox="0 0 16 16"><path d="M3.5 1.5h6l3 3v10h-9z" fill="#ffffff" stroke="#7a7a7a" stroke-width="1"/><path d="M9.5 1.5v3h3" fill="none" stroke="#7a7a7a" stroke-width="1"/></svg>';
}

/* ------------------------- search & data ------------------------- */

function newSearch(resetSelection) {
  state.seq++;
  state.refreshing = false;
  state.blocks.clear();
  state.pending.clear();
  state.total = 0;
  state.selected = resetSelection ? -1 : state.selected;
  lastHtml = '';
  bodyEl.scrollTop = 0;
  rowsEl.innerHTML = '';
  updateStatus();
  fetchBlock(0);
  requestRender();
}

async function fetchBlock(b) {
  if (state.blocks.has(b) || state.pending.has(b)) return;
  const seq = state.seq;
  state.pending.add(b);
  try {
    const res = await invoke('search', {
      query: state.query,
      sort: state.sort,
      desc: state.desc,
      offset: b * BLOCK,
      limit: BLOCK,
      filter: state.filter || null,
      clean: state.clean,
      volume: scopeVolume(),
    });
    if (seq !== state.seq) return;
    state.blocks.set(b, res.rows);
    state.total = res.total;
    state.elapsed = res.elapsed_ms;
    if (state.selected < 0 && res.total > 0) state.selected = 0;
    updateStatus();
    requestRender();
  } catch (e) {
    console.error('search failed', e);
  } finally {
    state.pending.delete(b);
  }
}

let refreshInFlight = false;

/**
 * Silent background refresh.
 * - never clears the list or bumps state.seq (in-flight scroll fetches stay valid)
 * - does nothing at all when the visible rows did not change
 * - when the row set shifted and the user is scrolled away from the top, it waits
 *   until they scroll back before swapping, so nothing blanks out under the cursor
 */
async function softRefresh() {
  if (refreshInFlight || state.scanning) return;
  refreshInFlight = true;
  state.lastRefreshAt = Date.now();
  const scopeKey = () => `${state.query}\u0000${state.sort}\u0000${state.desc}\u0000${state.filter}\u0000${state.clean}\u0000${scopeVolume()}`;
  const key = scopeKey();
  try {
    const res = await invoke('search', {
      query: state.query,
      sort: state.sort,
      desc: state.desc,
      offset: 0,
      limit: BLOCK,
      filter: state.filter || null,
      clean: state.clean,
      volume: scopeVolume(),
    });
    if (key !== scopeKey()) return;
    const cur0 = state.blocks.get(0);
    const sameRows =
      !!cur0 &&
      cur0.length === res.rows.length &&
      cur0.every((r, i) => {
        const n = res.rows[i];
        return r.id === n.id && r.size === n.size && r.mtime === n.mtime && r.name === n.name;
      });
    const sameTotal = res.total === state.total;
    if (sameRows && sameTotal) return; // nothing visible changed: leave the DOM alone
    if (!sameTotal) {
      const { ratio } = geometry();
      const firstRow = Math.floor((bodyEl.scrollTop * ratio) / ROW_H);
      if (firstRow > BLOCK) return; // user is scrolled far down: refresh later
    }
    let nb;
    if (sameTotal) {
      nb = new Map(state.blocks);
      nb.set(0, res.rows);
    } else {
      nb = new Map();
      nb.set(0, res.rows);
    }
    state.blocks = nb;
    state.total = res.total;
    state.elapsed = res.elapsed_ms;
    if (state.selected >= state.total) state.selected = state.total ? state.total - 1 : -1;
    updateStatus();
    requestRender();
  } catch (e) {
    /* ignore */
  } finally {
    refreshInFlight = false;
  }
}

function maybeSoftRefresh(force) {
  if (state.scanning || refreshInFlight) return;
  const now = Date.now();
  if (!force) {
    if (now - state.lastInputAt < 900) return; // don't fight with typing
    if (now - state.lastScrollAt < 1500) return; // don't refresh while scrolling
    const bigEmpty = state.query.trim() === '' && state.total > 300000;
    const interval = bigEmpty ? 5000 : 2000;
    if (now - state.lastRefreshAt < interval) return;
  }
  softRefresh();
}

function geometry() {
  const H = state.total * ROW_H;
  const ratio = H > MAX_SCROLL_H ? H / MAX_SCROLL_H : 1;
  const scrollH = Math.ceil(H / ratio);
  return { H, ratio, scrollH };
}

let renderQueued = false;
function requestRender() {
  if (renderQueued) return;
  renderQueued = true;
  requestAnimationFrame(() => {
    renderQueued = false;
    render();
  });
}

function render() {
  const total = state.total;
  const { ratio, scrollH } = geometry();
  spacerEl.style.height = scrollH + 'px';
  if (total === 0) {
    if (lastHtml !== '') {
      rowsEl.innerHTML = '';
      lastHtml = '';
    }
    return;
  }
  const scrollTop = Math.min(bodyEl.scrollTop, scrollH);
  const virtualTop = scrollTop * ratio;
  const viewH = bodyEl.clientHeight || 500;
  const first = Math.floor(virtualTop / ROW_H);
  const visCount = Math.ceil(viewH / ROW_H) + 1;
  const start = Math.max(0, first - OVERSCAN);
  const end = Math.min(total, first + visCount + OVERSCAN);

  for (let b = Math.floor(start / BLOCK); b <= Math.floor((end - 1) / BLOCK); b++) fetchBlock(b);

  let html = '';
  for (let i = start; i < end; i++) {
    const b = Math.floor(i / BLOCK);
    const rows = state.blocks.get(b);
    const y = i * ROW_H - virtualTop;
    if (!rows || !rows[i % BLOCK]) {
      html += `<div class="row" style="transform:translateY(${y}px)"></div>`;
      continue;
    }
    const r = rows[i % BLOCK];
    const sel = i === state.selected ? ' sel' : '';
    html +=
      `<div class="row${sel}" data-i="${i}" style="transform:translateY(${y}px)">` +
      `<div class="c c-icon">${iconSvg(r.is_dir)}</div>` +
      `<div class="c c-name">${esc(r.name)}</div>` +
      `<div class="c c-path">${esc(parentOf(r.path))}</div>` +
      `<div class="c c-size">${r.is_dir ? '' : fmtNum(r.size)}</div>` +
      `<div class="c c-mtime">${fmtTime(r.mtime)}</div>` +
      `</div>`;
  }
  // Only touch the DOM when something visible actually changed -> no flicker.
  if (html !== lastHtml) {
    rowsEl.innerHTML = html;
    lastHtml = html;
  }
}

function rowAt(i) {
  const b = Math.floor(i / BLOCK);
  const rows = state.blocks.get(b);
  if (!rows) {
    fetchBlock(b);
    return null;
  }
  return rows[i % BLOCK] || null;
}

function ensureVisible(i) {
  const { ratio } = geometry();
  const viewH = bodyEl.clientHeight;
  const rowTop = (i * ROW_H) / ratio;
  const rowBot = ((i + 1) * ROW_H) / ratio;
  if (rowTop < bodyEl.scrollTop) bodyEl.scrollTop = rowTop;
  else if (rowBot > bodyEl.scrollTop + viewH) bodyEl.scrollTop = rowBot - viewH;
}

function select(i, scroll) {
  if (state.total === 0) return;
  i = Math.max(0, Math.min(state.total - 1, i));
  const changed = i !== state.selected;
  state.selected = i;
  if (scroll) ensureVisible(i);
  updateStatus();
  requestRender();
  if (changed && qlOpen) {
    const r = rowAt(i);
    if (r && r.path !== qlPath) openQuickLook(r);
  }
}

/* ------------------------- Quick Look (spacebar preview) ------------------------- */

async function openQuickLook(r) {
  if (!r) return;
  try {
    await invoke('quick_look', { path: r.path });
    qlOpen = true;
    qlPath = r.path;
  } catch (e) {
    console.error('quick look failed', e);
  }
}

function closeQuickLook() {
  if (qlOpen) {
    invoke('close_quick_look').catch(() => {});
    qlOpen = false;
    qlPath = null;
  }
}

function toggleQuickLook() {
  if (qlOpen) {
    closeQuickLook();
    return;
  }
  if (state.selected >= 0) {
    const r = rowAt(state.selected);
    if (r) openQuickLook(r);
  }
}

function setupQuickLookEvents() {
  try {
    const ev = window.__TAURI__.event;
    ev.listen('ql-closed', () => {
      qlOpen = false;
      qlPath = null;
    });
    ev.listen('ql-nav', (e) => {
      const dir = e.payload === 'next' ? 1 : e.payload === 'prev' ? -1 : 0;
      if (dir !== 0 && qlOpen) select(state.selected + dir, true);
    });
  } catch (e) {
    console.warn('quicklook events unavailable', e);
  }
}

/* ------------------------- status ------------------------- */

function updateStatus() {
  const t = L();
  updateScanModal();
  const n = state.total;
  statusRight.textContent = t.objects(n);
  if (state.scanning) {
    const parts = state.volumes
      .filter((v) => v.scanning)
      .map((v) => {
        const nm = v.root === '/' ? t.locThisMac : baseName(v.root);
        if (!v.bg) return nm;
        if ((v.progress ?? -1) >= 0) return `${nm} ${Math.round(v.progress * 100)}%`;
        return `${nm} (${t.scannedN(fmtNum(v.scanned || 0))})`;
      });
    statusLeft.textContent = t.scanning(parts);
    return;
  }
  const r = state.selected >= 0 ? rowAt(state.selected) : null;
  if (r) {
    statusLeft.textContent = r.is_dir ? r.path : `${r.path}    ${t.bytes(r.size)}`;
  } else {
    statusLeft.textContent = '';
  }
}

/* ------------------------- scan progress modal ------------------------- */

function fmtEta(sec) {
  if (sec < 0) return '';
  const s = Math.max(0, Math.round(sec));
  if (s < 60) return LANG === 'zh' ? '1 分钟以内' : '< 1 min';
  const m = Math.round(s / 60);
  if (m < 60) return LANG === 'zh' ? `${m} 分钟` : `${m} min`;
  const h = Math.floor(m / 60);
  const mm = m % 60;
  return LANG === 'zh' ? `${h} 小时 ${mm} 分钟` : `${h} h ${mm} min`;
}

function updateScanModal() {
  const t = L();
  const box = document.getElementById('scanmodal');
  const scanning = (state.volumes || []).filter((v) => v.scanning && !v.bg);
  if (!scanning.length) {
    box.classList.add('hidden');
    state.scanModalDismissed = false;
    return;
  }
  if (state.scanModalDismissed) {
    box.classList.add('hidden');
    return;
  }
  box.classList.remove('hidden');
  const known = scanning.filter((v) => (v.progress || 0) >= 0);
  const fill = document.getElementById('scan-fill');
  if (known.length) {
    const pct = known.reduce((a, v) => a + Math.max(0, Math.min(1, v.progress || 0)), 0) / known.length;
    fill.style.width = Math.round(pct * 100) + '%';
    fill.classList.remove('indeterminate');
  } else {
    fill.style.width = '100%';
    fill.classList.add('indeterminate');
  }
  document.getElementById('scan-title').textContent = t.scanTitle;
  document.getElementById('scan-hint').textContent = t.scanHint;
  document.getElementById('scan-bg').textContent = t.scanBg;
  const slow = scanning.filter((v) => v.slow_ntfs).map((v) => (v.root === '/' ? t.locThisMac : baseName(v.root)));
  const sub = document.getElementById('scan-sub');
  sub.textContent = slow.length ? t.scanSlowNtfs(slow.join(', ')) : '';
  sub.style.display = slow.length ? '' : 'none';
  document.getElementById('scan-text').innerHTML = scanning
    .map((v) => {
      const name = v.root === '/' ? t.locThisMac : baseName(v.root);
      const unknown = (v.progress || 0) < 0;
      const p = Math.round((v.progress || 0) * 100);
      const right = unknown
        ? esc(t.scannedN(fmtNum(v.scanned || 0)))
        : esc(v.eta_secs >= 0 ? t.scanEta(fmtEta(v.eta_secs)) : t.scanEtaUnknown);
      return `<div class="scan-line"><span class="sn">${esc(name)}</span><span class="sp">${unknown ? '' : p + '%'}</span><span class="se">${right}</span></div>`;
    })
    .join('');
}

async function pollStatus() {
  try {
    const st = await invoke('status');
    state.wasScanning = state.scanning;
    if (!state.wasScanning && st.scanning) state.scanModalDismissed = false;
    state.scanning = st.scanning;
    state.volumes = st.volumes;
    const rk = st.volumes.map((v) => v.root).join('|');
    if (rk !== state.rootsKey) {
      state.rootsKey = rk;
      updateVolBtn();
    }
    if (st.change_seq !== state.changeSeq) {
      const first = state.changeSeq === -1;
      state.changeSeq = st.change_seq;
      if (!first) maybeSoftRefresh(false);
    }
    if (state.wasScanning && !st.scanning) maybeSoftRefresh(true);
    updateStatus();
  } catch (e) {
    /* ignore */
  }
  setTimeout(pollStatus, 800);
}

/* ------------------------- toast notifications ------------------------- */

let toastTimer = null;
function hideToast() {
  const box = document.getElementById('toast');
  if (box) box.classList.add('hidden');
  if (toastTimer) {
    clearTimeout(toastTimer);
    toastTimer = null;
  }
}
function showToast(msg, opts = {}) {
  const box = document.getElementById('toast');
  if (!box) return;
  const act = document.getElementById('toast-act');
  document.getElementById('toast-msg').textContent = msg;
  if (opts.actionLabel && opts.onAction) {
    act.textContent = opts.actionLabel;
    act.classList.remove('hidden');
    act.onclick = () => {
      hideToast();
      opts.onAction();
    };
  } else {
    act.classList.add('hidden');
    act.onclick = null;
  }
  box.classList.remove('hidden');
  if (toastTimer) clearTimeout(toastTimer);
  toastTimer = setTimeout(hideToast, opts.duration || 9000);
}
document.getElementById('toast-close').addEventListener('click', hideToast);

/* ------------------------- settings (permissions) ------------------------- */

async function refreshPermissions() {
  const t = L();
  let list = [];
  try {
    list = await invoke('check_permissions');
  } catch (e) {
    list = [];
  }
  const box = document.getElementById('set-perms');
  box.innerHTML = list
    .map((p) => {
      const d = t.settings.permDesc[p.id] || [p.id, ''];
      const st = !p.exists ? t.settings.na : p.ok ? t.settings.ok : t.settings.denied;
      const cls = !p.exists ? 'na' : p.ok ? 'ok' : 'no';
      let btn = '';
      if (p.exists) {
        if (p.ok) btn = `<span class="set-btn" data-open="${p.id}">${esc(t.settings.grant)}</span>`;
        else if (p.id === 'fda') btn = `<span class="set-btn" data-open="fda">${esc(t.settings.grant)}</span>`;
        else btn = `<span class="set-btn" data-req="${p.id}">${esc(t.settings.request)}</span>`;
      }
      return `<div class="set-row"><div class="set-info"><div class="set-name">${esc(d[0])}</div><div class="set-desc">${esc(d[1])}</div></div><span class="set-badge ${cls}">${esc(st)}</span>${btn}</div>`;
    })
    .join('');
}

function renderSettingsIndex() {
  const t = L();
  const box = document.getElementById('set-index');
  const rows = (state.volumes || [])
    .map((v) => {
      const name = v.root === '/' ? t.locThisMac : baseName(v.root);
      const cnt = v.scanning ? '…' : t.objects(v.count);
      return `<div class="set-idx-row"><span>${esc(name)} <span style="color:#888">${esc(v.root)}</span></span><span class="cnt">${esc(cnt)}</span></div>`;
    })
    .join('');
  box.innerHTML = rows + `<div class="set-dir">${esc(t.settings.indexDir)}</div>`;
}

function applySettingsLang() {
  const t = L();
  document.getElementById('set-title').textContent = t.settings.title;
  document.getElementById('set-perm-title').textContent = t.settings.permTitle;
  document.getElementById('set-note').textContent = t.settings.note;
  document.getElementById('set-index-title').textContent = t.settings.indexTitle;
  document.getElementById('set-recheck').textContent = t.settings.recheck;
  document.getElementById('set-rescan').textContent = t.settings.rescan;
  document.getElementById('set-restart').textContent = t.settings.restart;
  document.getElementById('set-close').textContent = t.settings.close;
}

async function openSettings() {
  hideMenus();
  document.getElementById('settings').classList.remove('hidden');
  applySettingsLang();
  await refreshPermissions();
  renderSettingsIndex();
}

document.getElementById('set-perms').addEventListener('click', async (e) => {
  const openBtn = e.target.closest('[data-open]');
  if (openBtn) {
    invoke('open_privacy_settings', { kind: openBtn.dataset.open }).catch(() => {});
    return;
  }
  const reqBtn = e.target.closest('[data-req]');
  if (reqBtn) {
    try {
      await invoke('request_folder_access', { kind: reqBtn.dataset.req });
    } catch (err) {}
    setTimeout(refreshPermissions, 600);
  }
});
document.getElementById('set-recheck').addEventListener('click', async () => {
  await refreshPermissions();
  renderSettingsIndex();
});
document.getElementById('set-rescan').addEventListener('click', () => {
  rescanAll();
  setTimeout(renderSettingsIndex, 300);
});
document.getElementById('set-restart').addEventListener('click', () => {
  invoke('restart_app').catch(() => {});
});
document.getElementById('set-close').addEventListener('click', () => {
  document.getElementById('settings').classList.add('hidden');
});
document.getElementById('scan-bg').addEventListener('click', () => {
  state.scanModalDismissed = true;
  document.getElementById('scanmodal').classList.add('hidden');
});

/* ------------------------- language ------------------------- */

function applyLang() {
  const t = L();
  document.documentElement.lang = LANG === 'zh' ? 'zh-CN' : 'en';
  document.querySelectorAll('#menubar .menu').forEach((m) => {
    const k = m.dataset.menu;
    if (t.menus[k]) m.textContent = t.menus[k];
  });
  qEl.placeholder = t.placeholder;
  filterBtn.title = t.filterTitle;
  updateCleanBtn();
  updateControls();
  headerEl.querySelector('.col-name .ct').textContent = t.cols.name;
  headerEl.querySelector('.col-path .ct').textContent = t.cols.path;
  headerEl.querySelector('.col-size .ct').textContent = t.cols.size;
  headerEl.querySelector('.col-mtime .ct').textContent = t.cols.mtime;
  dropOverlay.textContent = t.dropHint;
  document.getElementById('about-v1').textContent = t.about.v1;
  document.getElementById('about-dev').textContent = t.about.dev;
  document.getElementById('about-gh-label').textContent = t.about.ghLabel;
  const gh = document.getElementById('about-gh');
  gh.textContent = t.about.ghText;
  gh.onclick = (e) => {
    e.preventDefault();
    invoke('open_path', { path: t.about.ghUrl }).catch(() => {});
  };
  document.getElementById('about-lic').textContent = t.about.lic;
  document.getElementById('about-close').textContent = t.about.ok;
  const f = FILTERS.find((x) => x.key === state.filter);
  if (state.filter && f) {
    filterLabel.textContent = filterLabelOf(f);
  } else {
    filterLabel.textContent = '';
  }
  if (!filterPop.classList.contains('hidden')) buildFilterPop();
  if (!volPop.classList.contains('hidden')) buildVolPop();
  updateVolBtn();
  updateStatus();
  if (!document.getElementById('settings').classList.contains('hidden')) {
    applySettingsLang();
    refreshPermissions();
    renderSettingsIndex();
  }
  lastHtml = '';
  requestRender();
}

function setLang(lang) {
  LANG = lang;
  localStorage.setItem('ev.lang', lang);
  hideMenus();
  applyLang();
}

/* ------------------------- events ------------------------- */

let searchTimer = null;
function onQueryEdited() {
  state.query = qEl.value;
  state.lastInputAt = Date.now();
  updateVolBtn();
  clearTimeout(searchTimer);
  searchTimer = setTimeout(() => newSearch(true), 40);
}
qEl.addEventListener('input', onQueryEdited);

bodyEl.addEventListener(
  'scroll',
  () => {
    state.lastScrollAt = Date.now();
    requestRender();
  },
  { passive: true }
);
window.addEventListener('resize', () => requestRender());

rowsEl.addEventListener('mousedown', (e) => {
  e.preventDefault();
  hideMenus();
  // Move focus off the search box so Space triggers Quick Look (Finder style).
  // Typing any printable key is redirected back into the search box.
  qEl.blur();
  bodyEl.focus({ preventScroll: true });
  const el = e.target.closest('.row');
  if (el && el.dataset.i !== undefined) select(parseInt(el.dataset.i, 10), false);
});
rowsEl.addEventListener('dblclick', (e) => {
  const el = e.target.closest('.row');
  if (el && el.dataset.i !== undefined) {
    const r = rowAt(parseInt(el.dataset.i, 10));
    if (r) invoke('open_path', { path: r.path });
  }
});
rowsEl.addEventListener('contextmenu', (e) => {
  e.preventDefault();
  const el = e.target.closest('.row');
  if (!el || el.dataset.i === undefined) return;
  const i = parseInt(el.dataset.i, 10);
  select(i, false);
  const r = rowAt(i);
  if (r) showCtxMenu(e.clientX, e.clientY, r);
});

document.addEventListener('keydown', (e) => {
  const meta = e.metaKey || e.ctrlKey;
  const inInput = document.activeElement === qEl;

  // Typing while the list has focus goes to the search box (classic behaviour)
  if (!inInput && e.key.length === 1 && !meta && !e.altKey && e.key !== ' ') {
    e.preventDefault();
    qEl.focus();
    qEl.value += e.key;
    qEl.setSelectionRange(qEl.value.length, qEl.value.length);
    onQueryEdited();
    return;
  }
  // Space = Quick Look (when the list, not the search box, has focus)
  if (e.key === ' ' && !inInput) {
    e.preventDefault();
    toggleQuickLook();
    return;
  }

  if (e.key === 'ArrowDown') {
    e.preventDefault();
    select(state.selected + 1, true);
  } else if (e.key === 'ArrowUp') {
    e.preventDefault();
    select(state.selected - 1, true);
  } else if (e.key === 'PageDown') {
    e.preventDefault();
    select(state.selected + Math.max(1, Math.floor(bodyEl.clientHeight / ROW_H) - 1), true);
  } else if (e.key === 'PageUp') {
    e.preventDefault();
    select(state.selected - Math.max(1, Math.floor(bodyEl.clientHeight / ROW_H) - 1), true);
  } else if (e.key === 'Home') {
    if (inInput && qEl.selectionStart > 0) return;
    e.preventDefault();
    select(0, true);
  } else if (e.key === 'End') {
    e.preventDefault();
    select(state.total - 1, true);
  } else if (e.key === 'Enter') {
    if (state.selected >= 0) {
      const r = rowAt(state.selected);
      if (r) invoke('open_path', { path: r.path });
    }
  } else if (e.key === 'Escape') {
    if (qlOpen) {
      closeQuickLook();
    } else if (
      !ctxMenu.classList.contains('hidden') ||
      !menuPop.classList.contains('hidden') ||
      !filterPop.classList.contains('hidden') ||
      !volPop.classList.contains('hidden')
    ) {
      hideMenus();
    } else if (qEl.value) {
      qEl.value = '';
      onQueryEdited();
    }
  } else if (meta && e.key.toLowerCase() === 'c') {
    if (state.selected >= 0) {
      const r = rowAt(state.selected);
      if (r) invoke('copy_text', { text: r.path });
    }
  } else if (e.key === 'F5') {
    e.preventDefault();
    rescanAll();
  } else if (meta && e.key.toLowerCase() === 'f') {
    e.preventDefault();
    qEl.focus();
    qEl.select();
  }
});

/* ------------------------- context menu ------------------------- */

function showCtxMenu(x, y, row) {
  const t = L();
  hideMenus();
  const items = [
    { label: t.ctx.open, key: 'Enter', fn: () => invoke('open_path', { path: row.path }) },
    { label: t.ctx.openPath, fn: () => invoke('reveal_path', { path: row.path }) },
    { sep: true },
    { label: t.ctx.copyFull, key: 'Ctrl+C', fn: () => invoke('copy_text', { text: row.path }) },
    { label: t.ctx.copyName, fn: () => invoke('copy_text', { text: row.name }) },
    { label: t.ctx.copyPath, fn: () => invoke('copy_text', { text: parentOf(row.path) }) },
  ];
  ctxMenu.innerHTML = items
    .map((it, idx) =>
      it.sep ? '<div class="sep"></div>' : `<div class="mi" data-idx="${idx}"><span>${esc(it.label)}</span><span class="key">${it.key || ''}</span></div>`
    )
    .join('');
  ctxMenu.classList.remove('hidden');
  const w = ctxMenu.offsetWidth, h = ctxMenu.offsetHeight;
  ctxMenu.style.left = Math.min(x, window.innerWidth - w - 4) + 'px';
  ctxMenu.style.top = Math.min(y, window.innerHeight - h - 4) + 'px';
  ctxMenu.onclick = (e) => {
    const mi = e.target.closest('.mi');
    if (!mi) return;
    const it = items[parseInt(mi.dataset.idx, 10)];
    hideMenus();
    if (it && it.fn) it.fn();
  };
}

function hideMenus() {
  ctxMenu.classList.add('hidden');
  menuPop.classList.add('hidden');
  filterPop.classList.add('hidden');
  volPop.classList.add('hidden');
  document.querySelectorAll('#menubar .menu.open').forEach((m) => m.classList.remove('open'));
}

/* ------------------------- shield button (hide system / cache / junk files) ------------------------- */

function updateCleanBtn() {
  const t = L();
  cleanBtn.classList.toggle('active', state.clean);
  cleanLabel.textContent = state.clean ? t.cleanOn : t.cleanOff;
  cleanBtn.title = state.clean ? t.cleanTitleOn : t.cleanTitleOff;
  const svg = cleanBtn.querySelector('svg');
  if (svg) {
    svg.querySelectorAll('path').forEach((p) => p.setAttribute('stroke', state.clean ? '#14532d' : '#444'));
    if (svg.querySelector('path:nth-child(2)')) svg.querySelector('path:nth-child(2)').style.display = state.clean ? '' : 'none';
  }
}

function toggleClean() {
  state.clean = !state.clean;
  localStorage.setItem('ev.clean', state.clean ? '1' : '0');
  updateCleanBtn();
  newSearch(true);
}

function updateControls() {
  const wrap = document.getElementById('searchwrap');
  wrap.classList.toggle('nocontrols', !state.showControls);
  if (!state.showControls) {
    filterPop.classList.add('hidden');
    volPop.classList.add('hidden');
  }
}

function toggleControls() {
  state.showControls = !state.showControls;
  localStorage.setItem('ev.controls', state.showControls ? '1' : '0');
  updateControls();
}

cleanBtn.addEventListener('mousedown', (e) => {
  e.preventDefault();
  hideMenus();
  toggleClean();
});

/* ------------------------- filter button (funnel at right of search box) ------------------------- */

function buildFilterPop() {
  filterPop.innerHTML = FILTERS.map((f, i) => {
    const on = f.key === state.filter ? ' on' : '';
    return `<div class="fi${on}" data-key="${f.key}" data-i="${i}"><span>${filterLabelOf(f)}</span><span class="en">${filterSubOf(f)}</span></div>`;
  }).join('');
}

function setFilter(key) {
  state.filter = key;
  const f = FILTERS.find((x) => x.key === key);
  if (key && f) {
    filterLabel.textContent = filterLabelOf(f);
    filterBtn.classList.add('active');
  } else {
    filterLabel.textContent = '';
    filterBtn.classList.remove('active');
  }
  filterPop.classList.add('hidden');
  newSearch(true);
}

filterBtn.addEventListener('mousedown', (e) => {
  e.preventDefault();
  const open = !filterPop.classList.contains('hidden');
  hideMenus();
  if (open) return;
  buildFilterPop();
  filterPop.classList.remove('hidden');
  filterPop.onmousedown = (ev) => ev.preventDefault();
  filterPop.onclick = (ev) => {
    const it = ev.target.closest('.fi');
    if (it) setFilter(it.dataset.key);
  };
});

/* ------------------------- location (volume / folder) selector ------------------------- */

function baseName(p) {
  const t = p.replace(/\/+$/, '');
  const i = t.lastIndexOf('/');
  return i < 0 ? t : t.slice(i + 1) || '/';
}

function currentScopeRoot() {
  const m = /^path:"([^"]*)"\s*/.exec(qEl.value);
  return m ? m[1] : '';
}

/**
 * Volume filter sent to the backend. The internal disk "/" needs an explicit volume
 * filter because every path starts with "/"; other scopes are covered by the path: prefix.
 */
function scopeVolume() {
  return currentScopeRoot() === '/' ? '/' : null;
}

function updateVolBtn() {
  const t = L();
  volBtn.title = t.locTitle;
  const root = currentScopeRoot();
  if (!root) {
    volLabel.textContent = t.locAll;
    volBtn.classList.remove('active');
  } else {
    volLabel.textContent = root === '/' ? t.locThisMac : baseName(root);
    volBtn.classList.add('active');
  }
}

function buildVolPop() {
  const t = L();
  const cur = currentScopeRoot();
  const items = [];
  items.push({ root: '', name: t.locAll, sub: '', count: '', on: cur === '' });
  for (const v of state.volumes) {
    const name = v.root === '/' ? t.locThisMac : baseName(v.root);
    items.push({
      root: v.root,
      name,
      sub: v.root,
      count: v.scanning ? '…' : fmtNum(v.count),
      on: cur === v.root,
    });
  }
  volPop.innerHTML = items
    .map(
      (it) =>
        `<div class="vi${it.on ? ' on' : ''}" data-root="${esc(it.root)}"><span class="vname">${esc(it.name)}</span><span class="vroot">${esc(it.sub)}</span><span class="vcount">${esc(it.count)}</span></div>`
    )
    .join('');
}

/** Scope the search to `root` ('' = all locations, a folder/volume path = path:"..."). */
function setVolumeScope(root) {
  const rest = qEl.value.replace(/^path:"[^"]*"\s*/, '');
  if (!root) {
    qEl.value = rest;
  } else {
    qEl.value = `path:"${root}" ` + rest;
  }
  volPop.classList.add('hidden');
  qEl.focus();
  qEl.setSelectionRange(qEl.value.length, qEl.value.length);
  onQueryEdited();
}

volBtn.addEventListener('mousedown', (e) => {
  e.preventDefault();
  const open = !volPop.classList.contains('hidden');
  hideMenus();
  if (open) return;
  buildVolPop();
  volPop.classList.remove('hidden');
  volPop.onmousedown = (ev) => ev.preventDefault();
  volPop.onclick = (ev) => {
    const it = ev.target.closest('.vi');
    if (it) setVolumeScope(it.dataset.root);
  };
});

/* ------------------------- drag & drop folder / disk onto the window ------------------------- */

let lastDropTs = 0;

function handleDroppedPaths(paths) {
  const now = Date.now();
  if (now - lastDropTs < 400) return; // de-dupe the two event channels
  lastDropTs = now;
  if (!paths || !paths.length) return;
  let p = String(paths[0]);
  while (p.length > 1 && p.endsWith('/')) p = p.slice(0, -1);
  if (!p) return;
  // Dropping a mounted volume icon (from the Desktop / Finder sidebar) scopes to that volume.
  // Dropping "/" (Macintosh HD) means "all locations".
  const vol = state.volumes.find((v) => v.root === p);
  if (vol) {
    setVolumeScope(vol.root);
    return;
  }
  setVolumeScope(p);
}

function setupDragDrop() {
  try {
    const wv = window.__TAURI__.webview;
    if (wv && wv.getCurrentWebview) {
      wv.getCurrentWebview().onDragDropEvent((event) => {
        const t = event.payload && event.payload.type;
        if (t === 'enter' || t === 'over') {
          dropOverlay.classList.remove('hidden');
        } else if (t === 'drop') {
          dropOverlay.classList.add('hidden');
          handleDroppedPaths(event.payload.paths || []);
        } else {
          dropOverlay.classList.add('hidden');
        }
      });
    }
  } catch (e) {
    console.warn('onDragDropEvent unavailable', e);
  }
  try {
    const ev = window.__TAURI__.event;
    ev.listen('tauri://drag-enter', () => dropOverlay.classList.remove('hidden'));
    ev.listen('tauri://drag-over', () => dropOverlay.classList.remove('hidden'));
    ev.listen('tauri://drag-leave', () => dropOverlay.classList.add('hidden'));
    ev.listen('tauri://drag-drop', (e) => {
      dropOverlay.classList.add('hidden');
      handleDroppedPaths((e.payload && e.payload.paths) || []);
    });
  } catch (e) {
    console.warn('drag-drop events unavailable', e);
  }
}

document.addEventListener('mousedown', (e) => {
  if (
    !e.target.closest('#ctxmenu') &&
    !e.target.closest('#menupop') &&
    !e.target.closest('#menubar') &&
    !e.target.closest('#filterbtn') &&
    !e.target.closest('#filterpop') &&
    !e.target.closest('#cleanbtn') &&
    !e.target.closest('#volbtn') &&
    !e.target.closest('#volpop')
  )
    hideMenus();
}, true);

/* ------------------------- in-window menu bar ------------------------- */

function rescanAll() {
  for (const v of state.volumes) {
    if (!v.scanning) invoke('rescan', { root: v.root }).catch(() => {});
  }
}

function buildMenuItems(kind) {
  const t = L();
  if (kind === 'file') {
    return [
      { label: t.fileMenu.rescan, key: 'F5', fn: rescanAll },
      { sep: true },
      { label: t.fileMenu.exit, fn: () => invoke('quit_app') },
    ];
  }
  if (kind === 'edit') {
    return [
      {
        label: t.editMenu.copyFull,
        key: 'Ctrl+C',
        fn: () => {
          if (state.selected >= 0) {
            const r = rowAt(state.selected);
            if (r) invoke('copy_text', { text: r.path });
          }
        },
      },
    ];
  }
  if (kind === 'view') {
    return [
      { label: t.viewMenu.refresh, key: 'F5', fn: rescanAll },
      { sep: true },
      { label: t.cleanMenu, check: state.clean, fn: toggleClean },
      { sep: true },
      { label: t.viewMenu.language + ' / ' + I18N.zh.viewMenu.language, header: true },
      { label: I18N.zh.langName.zh, check: LANG === 'zh', fn: () => setLang('zh') },
      { label: I18N.en.langName.en, check: LANG === 'en', fn: () => setLang('en') },
    ];
  }
  if (kind === 'search') {
    return [
      {
        label: t.searchMenu.matchCase,
        fn: () => {
          qEl.value = (qEl.value ? qEl.value + ' ' : '') + 'case:';
          qEl.focus();
          onQueryEdited();
        },
      },
    ];
  }
  if (kind === 'tools') {
    return [
      { label: t.toolsMenu.settings, key: '⌘,', fn: openSettings },
      { sep: true },
      { label: t.toolsMenu.showControls, check: state.showControls, fn: toggleControls },
    ];
  }
  if (kind === 'help') {
    return [{ label: t.helpMenu.about, fn: () => document.getElementById('about').classList.remove('hidden') }];
  }
  return [];
}

document.querySelectorAll('#menubar .menu').forEach((m) => {
  m.addEventListener('mousedown', (e) => {
    e.preventDefault();
    const kind = m.dataset.menu;
    const wasOpen = m.classList.contains('open');
    hideMenus();
    if (wasOpen) return;
    const items = buildMenuItems(kind);
    if (!items || items.length === 0) return;
    m.classList.add('open');
    menuPop.innerHTML = items
      .map((it, idx) => {
        if (it.sep) return '<div class="sep"></div>';
        if (it.header) return `<div class="mh">${esc(it.label)}</div>`;
        return `<div class="mi" data-idx="${idx}"><span>${it.check ? '&#10003; ' : ''}${esc(it.label)}</span><span class="key">${it.key || ''}</span></div>`;
      })
      .join('');
    menuPop.classList.remove('hidden');
    const r = m.getBoundingClientRect();
    menuPop.style.left = r.left + 'px';
    menuPop.style.top = r.bottom + 'px';
    menuPop.onclick = (e) => {
      const mi = e.target.closest('.mi');
      if (!mi) return;
      const it = items[parseInt(mi.dataset.idx, 10)];
      hideMenus();
      if (it && it.fn) it.fn();
    };
  });
});

document.getElementById('about-close').addEventListener('click', () => {
  document.getElementById('about').classList.add('hidden');
});

/* ------------------------- header sorting ------------------------- */

headerEl.querySelectorAll('.col[data-sort]').forEach((col) => {
  col.addEventListener('mousedown', (e) => {
    e.preventDefault();
    const s = col.dataset.sort;
    if (state.sort === s) state.desc = !state.desc;
    else {
      state.sort = s;
      state.desc = false;
    }
    headerEl.querySelectorAll('.col').forEach((c) => c.classList.remove('asc', 'desc'));
    col.classList.add(state.desc ? 'desc' : 'asc');
    newSearch(true);
  });
});

/* ------------------------- boot ------------------------- */

(async function boot() {
  headerEl.querySelector('.col-name').classList.add('asc');
  applyLang();
  setupDragDrop();
  setupQuickLookEvents();
  try {
    const ev = window.__TAURI__.event;
    ev.listen('menu-settings', () => openSettings());
    ev.listen('menu-about', () => {
      hideMenus();
      document.getElementById('about').classList.remove('hidden');
    });
    ev.listen('volume-ready', (e) => {
      const p = (e && e.payload) || {};
      const t = L();
      const name = p.root === '/' ? t.locThisMac : baseName(p.root || '');
      if (p.ok) {
        showToast(t.volReady(name, fmtNum(p.count || 0)), {
          actionLabel: t.volView,
          onAction: () => {
            if (p.root) setVolumeScope(p.root);
            else newSearch(true);
          },
        });
      } else {
        showToast(t.volFailed(name), { duration: 7000 });
      }
    });
  } catch (e) {}
  qEl.focus();
  try {
    const st = await invoke('status');
    state.scanning = st.scanning;
    state.volumes = st.volumes;
    state.rootsKey = st.volumes.map((v) => v.root).join('|');
    state.changeSeq = st.change_seq;
  } catch (e) {}
  newSearch(true);
  pollStatus();
})();
