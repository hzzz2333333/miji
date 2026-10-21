const { invoke } = window.__TAURI__.core;

const $ = (sel, root = document) => root.querySelector(sel);
const $$ = (sel, root = document) => Array.from(root.querySelectorAll(sel));

const state = {
  boot: null,
  month: '',
  view: 'overview',
  ledgers: [],
  ledgerId: null,
  txs: [],
  summary: { expense_cents: 0, income_cents: 0, count: 0 },
  breakdown: [],
  trend: [],
  balances: [],
  filters: { kind: 'all', category_id: '', account_id: '', keyword: '' },
};

const WEEK = ['周日', '周一', '周二', '周三', '周四', '周五', '周六'];

/* ------------------------------------------------------------------ utils */

function esc(value) {
  return String(value ?? '').replace(/[&<>"']/g, (ch) => ({
    '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;',
  }[ch]));
}

function fmtMoney(cents) {
  const value = (cents || 0) / 100;
  return '¥' + value.toLocaleString('zh-CN', { minimumFractionDigits: 2, maximumFractionDigits: 2 });
}

function fmtCompact(cents) {
  const value = (cents || 0) / 100;
  if (Math.abs(value) >= 10000) return '¥' + (value / 10000).toFixed(1) + ' 万';
  return '¥' + value.toLocaleString('zh-CN', { maximumFractionDigits: 0 });
}

function monthLabel(month) {
  const [y, m] = month.split('-');
  return `${y} 年 ${Number(m)} 月`;
}

function parseAmountToCents(raw) {
  const cleaned = String(raw).replace(/[^\d.]/g, '');
  if (!cleaned) return 0;
  const value = Number.parseFloat(cleaned);
  if (!Number.isFinite(value)) return 0;
  return Math.round(value * 100);
}

function shiftMonth(month, delta) {
  const [y, m] = month.split('-').map(Number);
  const date = new Date(y, m - 1 + delta, 1);
  return `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, '0')}`;
}

function weekdayOf(iso) {
  const [y, m, d] = iso.split('-').map(Number);
  return WEEK[new Date(y, m - 1, d).getDay()];
}

function categoryOf(id) {
  return state.boot.categories.find((c) => c.id === id) || null;
}

function toast(message, type = 'ok') {
  const root = $('#toast-root');
  const el = document.createElement('div');
  el.className = 'toast' + (type === 'error' ? ' error' : '');
  el.textContent = message;
  root.appendChild(el);
  setTimeout(() => el.remove(), type === 'error' ? 4200 : 2400);
}

/* ------------------------------------------------------------------ theme */

function applyTheme(mode) {
  const dark = mode === 'dark' || (mode === 'system' && window.matchMedia('(prefers-color-scheme: dark)').matches);
  document.documentElement.dataset.theme = dark ? 'dark' : 'light';
  localStorage.setItem('miji.theme', mode);
}

/* ------------------------------------------------------------------ modal */

function openModal(html) {
  const root = $('#modal-root');
  root.innerHTML = `<div class="modal-backdrop"></div><div class="sheet">${html}</div>`;
  const close = () => { root.innerHTML = ''; };
  $('.modal-backdrop', root).addEventListener('click', close);
  const closeBtn = $('.sheet-close', root);
  if (closeBtn) closeBtn.addEventListener('click', close);
  return close;
}

function confirmDialog(title, text, okText = '删除') {
  return new Promise((resolve) => {
    const close = openModal(`
      <div class="sheet-head"><div class="sheet-title">${esc(title)}</div><button class="sheet-close">×</button></div>
      <p class="hint" style="line-height:1.7;margin:0 0 6px">${esc(text)}</p>
      <div class="sheet-actions">
        <button class="btn-secondary" id="cf-no">取消</button>
        <button class="primary-btn" id="cf-yes" style="background:var(--bad);color:#fff;box-shadow:none">${esc(okText)}</button>
      </div>`);
    $('#cf-no', $('#modal-root')).onclick = () => { close(); resolve(false); };
    $('#cf-yes', $('#modal-root')).onclick = () => { close(); resolve(true); };
    $('.sheet-close', $('#modal-root')).onclick = () => resolve(false);
    $('.modal-backdrop', $('#modal-root')).onclick = () => resolve(false);
  });
}

/* ------------------------------------------------------------------ ledgers */

function currentLedger() {
  return state.ledgers.find((item) => item.id === state.ledgerId) || null;
}

function updateLedgerUI() {
  const current = currentLedger();
  const emoji = $('#ledger-emoji');
  const name = $('#ledger-name');
  if (emoji) emoji.textContent = current ? current.icon : '🗂️';
  if (name) name.textContent = current ? current.name : '全部项目';
}

function ledgerRowHTML(item) {
  const active = item.id === state.ledgerId;
  return `<div class="ledger-row ${active ? 'active' : ''}" data-ledger="${item.id}">
    <span class="ledger-row-icon" style="background:${item.color}1f">${esc(item.icon)}</span>
    <span class="ledger-row-main">
      <span class="ledger-row-name">${esc(item.name)}</span>
      <span class="ledger-row-sub">${item.tx_count} 笔 · 支出 ${fmtMoney(item.expense_cents)}${item.last_date ? ' · 最近 ' + item.last_date.slice(5) : ''}</span>
    </span>
    <span class="ledger-row-actions">
      <button class="mini-btn" data-edit="${item.id}" title="编辑">改</button>
      <button class="mini-btn danger" data-del="${item.id}" title="删除">删</button>
    </span>
  </div>`;
}

async function openLedgerModal() {
  state.ledgers = await invoke('list_ledgers');
  let editing = null;
  const close = openModal(`
    <div class="sheet-head"><div class="sheet-title">项目</div><button class="sheet-close">×</button></div>
    <p class="hint" style="margin:-8px 0 12px">每个项目独立记账、独立统计；账户和分类是共用的。</p>
    <div id="ledger-list"></div>
    <div style="border-top:1px dashed var(--line);margin-top:8px;padding-top:14px">
      <div class="field-label" id="ldg-form-title">新建项目</div>
      <div style="display:grid;grid-template-columns:56px 1fr 46px;gap:8px">
        <input class="field-input" id="ldg-icon" value="📒" maxlength="4" />
        <input class="field-input" id="ldg-name" placeholder="例如：装修 / 旅行 / 某客户" />
        <input class="field-input" id="ldg-color" type="color" value="#F59E0B" style="height:41px;padding:3px" />
      </div>
      <div class="row-gap" style="margin-top:10px;justify-content:flex-end">
        <button class="btn-secondary" id="ldg-cancel" hidden>取消编辑</button>
        <button class="primary-btn" id="ldg-save">添加项目</button>
      </div>
    </div>`);

  const root = $('#modal-root');

  const paint = () => {
    $('#ledger-list', root).innerHTML = `
      <button class="ledger-row ${state.ledgerId === null ? 'active' : ''}" data-all="1">
        <span class="ledger-row-icon">🗂️</span>
        <span class="ledger-row-main">
          <span class="ledger-row-name">全部项目</span>
          <span class="ledger-row-sub">汇总所有项目的流水</span>
        </span>
        <span class="ledger-row-actions">${state.ledgerId === null ? '<span class="hint">当前</span>' : ''}</span>
      </button>
      ${state.ledgers.map(ledgerRowHTML).join('')}`;
  };
  paint();

  const resetForm = () => {
    editing = null;
    $('#ldg-form-title', root).textContent = '新建项目';
    $('#ldg-save', root).textContent = '添加项目';
    $('#ldg-cancel', root).hidden = true;
    $('#ldg-name', root).value = '';
    $('#ldg-icon', root).value = '📒';
    $('#ldg-color', root).value = '#F59E0B';
  };

  const switchTo = (id) => {
    state.ledgerId = id;
    localStorage.setItem('miji.ledger', id === null ? 'all' : id);
    updateLedgerUI();
    close();
    refresh();
  };

  $('#ledger-list', root).addEventListener('click', async (event) => {
    const editButton = event.target.closest('[data-edit]');
    const delButton = event.target.closest('[data-del]');
    const allRow = event.target.closest('[data-all]');
    const row = event.target.closest('[data-ledger]');

    if (editButton) {
      const item = state.ledgers.find((entry) => entry.id === editButton.dataset.edit);
      if (!item) return;
      editing = item;
      $('#ldg-icon', root).value = item.icon;
      $('#ldg-name', root).value = item.name;
      $('#ldg-color', root).value = item.color;
      $('#ldg-form-title', root).textContent = '编辑项目';
      $('#ldg-save', root).textContent = '保存修改';
      $('#ldg-cancel', root).hidden = false;
      $('#ldg-name', root).focus();
      return;
    }
    if (delButton) {
      const item = state.ledgers.find((entry) => entry.id === delButton.dataset.del);
      if (!item) return;
      if (!(await confirmDialog(`删除项目「${item.name}」？`, '项目下还有记录时会删除失败。'))) return;
      try {
        await invoke('delete_ledger', { id: item.id });
        state.ledgers = await invoke('list_ledgers');
        if (state.ledgerId === item.id) {
          state.ledgerId = (state.ledgers[0] || {}).id || null;
          localStorage.setItem('miji.ledger', state.ledgerId === null ? 'all' : state.ledgerId);
          updateLedgerUI();
        }
        paint();
        toast('项目已删除');
        refresh();
      } catch (error) {
        toast(String(error), 'error');
      }
      return;
    }
    if (allRow) { switchTo(null); return; }
    if (row) { switchTo(row.dataset.ledger); }
  });

  $('#ldg-cancel', root).onclick = resetForm;

  $('#ldg-save', root).onclick = async () => {
    const name = $('#ldg-name', root).value.trim();
    if (!name) { toast('请填写项目名称', 'error'); return; }
    try {
      const id = await invoke('save_ledger', {
        input: {
          id: editing ? editing.id : null,
          name,
          icon: $('#ldg-icon', root).value.trim() || '📒',
          color: $('#ldg-color', root).value,
        },
      });
      const creating = !editing;
      state.ledgers = await invoke('list_ledgers');
      if (creating) {
        state.ledgerId = id;
        localStorage.setItem('miji.ledger', id);
        updateLedgerUI();
      }
      resetForm();
      paint();
      toast('已保存');
      refresh();
    } catch (error) {
      toast(String(error), 'error');
    }
  };
}

/* ------------------------------------------------------------------ data */

async function loadOverview() {
  const month = state.month;
  const ledger_id = state.ledgerId;
  const [summary, breakdown, trend, txs] = await Promise.all([
    invoke('month_summary', { ledger_id, month }),
    invoke('category_breakdown', { ledger_id, month, kind: 'expense' }),
    invoke('monthly_trend', { ledger_id, months: 6 }),
    invoke('list_transactions', {
      ledger_id, month, kind: null, category_id: null, account_id: null, keyword: null,
    }),
  ]);
  state.summary = summary;
  state.breakdown = breakdown;
  state.trend = trend;
  state.txs = txs;
}

async function loadTransactions() {
  const f = state.filters;
  state.txs = await invoke('list_transactions', {
    ledger_id: state.ledgerId,
    month: state.month || null,
    kind: f.kind === 'all' ? null : f.kind,
    category_id: f.category_id || null,
    account_id: f.account_id || null,
    keyword: f.keyword || null,
  });
}

async function loadStats() {
  const month = state.month;
  const [summary, expense, income, trend] = await Promise.all([
    invoke('month_summary', { ledger_id: state.ledgerId, month }),
    invoke('category_breakdown', { ledger_id: state.ledgerId, month, kind: 'expense' }),
    invoke('category_breakdown', { ledger_id: state.ledgerId, month, kind: 'income' }),
    invoke('monthly_trend', { ledger_id: state.ledgerId, months: 12 }),
  ]);
  state.summary = summary;
  state.breakdown = expense;
  state.incomeBreakdown = income;
  state.trend = trend;
}

async function loadAccounts() {
  state.balances = await invoke('account_balances', { ledger_id: state.ledgerId });
}

/* ------------------------------------------------------------------ charts */

function donutSVG(items, totalCents, caption) {
  const size = 170;
  const radius = 62;
  const stroke = 22;
  const circumference = 2 * Math.PI * radius;
  let offset = 0;
  const segments = items.slice(0, 6).map((item) => {
    const fraction = totalCents > 0 ? item.amount_cents / totalCents : 0;
    const length = circumference * fraction;
    const seg = `<circle cx="${size / 2}" cy="${size / 2}" r="${radius}" fill="none"
        stroke="${item.color}" stroke-width="${stroke}" stroke-linecap="butt"
        stroke-dasharray="${length} ${circumference - length}"
        stroke-dashoffset="${-offset}"
        transform="rotate(-90 ${size / 2} ${size / 2})"></circle>`;
    offset += length;
    return seg;
  }).join('');

  return `<svg class="donut" width="${size}" height="${size}" viewBox="0 0 ${size} ${size}">
    <circle cx="${size / 2}" cy="${size / 2}" r="${radius}" fill="none" stroke="var(--panel-2)" stroke-width="${stroke}"></circle>
    ${segments}
    <text x="${size / 2}" y="${size / 2 - 6}" text-anchor="middle" font-size="11" fill="var(--muted)">${esc(caption)}</text>
    <text x="${size / 2}" y="${size / 2 + 17}" text-anchor="middle" font-size="15" font-weight="700" fill="var(--ink)">${fmtCompact(totalCents)}</text>
  </svg>`;
}

function legendHTML(items, totalCents) {
  if (!items.length) return '<div class="hint">本月还没有这笔数据</div>';
  return items.slice(0, 6).map((item) => `
    <div class="legend-row">
      <span class="legend-dot" style="background:${item.color}"></span>
      <span class="legend-name">${esc(item.icon)} ${esc(item.name)}</span>
      <span class="legend-val">${totalCents ? Math.round(item.amount_cents / totalCents * 100) : 0}%</span>
    </div>`).join('');
}

function trendHTML(points) {
  if (!points.length) return '<div class="empty">暂无趋势数据</div>';
  const max = Math.max(1, ...points.flatMap((p) => [p.expense_cents, p.income_cents]));
  const bars = points.map((point) => {
    const eh = point.expense_cents ? Math.max(2, Math.round(point.expense_cents / max * 100)) : 0;
    const ih = point.income_cents ? Math.max(2, Math.round(point.income_cents / max * 100)) : 0;
    return `<div class="trend-col" title="${point.month} 支出 ${fmtMoney(point.expense_cents)} / 收入 ${fmtMoney(point.income_cents)}">
      <div class="trend-bars">
        <div class="trend-bar expense" style="height:${eh}%"></div>
        <div class="trend-bar income" style="height:${ih}%"></div>
      </div>
      <div class="trend-label">${Number(point.month.slice(5))}月</div>
    </div>`;
  }).join('');
  return `<div class="trend">${bars}</div>
    <div class="row-gap" style="margin-top:10px;font-size:11.5px;color:var(--muted)">
      <span><span class="legend-dot" style="display:inline-block;background:var(--accent);margin-right:5px"></span>支出</span>
      <span><span class="legend-dot" style="display:inline-block;background:var(--ok);opacity:.65;margin-right:5px"></span>收入</span>
    </div>`;
}

function rankHTML(items, totalCents) {
  if (!items.length) return '<div class="empty">还没有记录</div>';
  const max = Math.max(1, ...items.map((i) => i.amount_cents));
  return `<div class="rank-list">${items.slice(0, 8).map((item) => `
    <div class="rank-row">
      <span>${esc(item.icon)}</span>
      <div>
        <div style="display:flex;justify-content:space-between;margin-bottom:4px">
          <span>${esc(item.name)}</span>
          <span class="hint">${totalCents ? Math.round(item.amount_cents / totalCents * 100) : 0}%</span>
        </div>
        <div class="rank-bar"><div class="rank-fill" style="width:${item.amount_cents / max * 100}%;background:${item.color}"></div></div>
      </div>
      <span class="rank-amount">${fmtMoney(item.amount_cents)}</span>
    </div>`).join('')}</div>`;
}

/* ------------------------------------------------------------------ views */

function txRowHTML(tx) {
  return `<div class="tx-row" data-tx="${tx.id}">
    <div class="tx-icon" style="background:${tx.category_color}1f">${esc(tx.category_icon)}</div>
    <div class="tx-main">
      <div class="tx-title">${esc(tx.category_name)}
        <span class="tx-tag">${esc(tx.account_name)}</span>
        ${state.ledgerId === null ? `<span class="tx-tag">${esc(tx.ledger_name)}</span>` : ''}
      </div>
      ${tx.note ? `<div class="tx-note">${esc(tx.note)}</div>` : ''}
    </div>
    <div class="tx-amount ${tx.kind}">${tx.kind === 'expense' ? '−' : '+'}${fmtMoney(tx.amount_cents).slice(1)}</div>
  </div>`;
}

function groupTxHTML(txs) {
  if (!txs.length) {
    return `<div class="empty"><span class="emoji">🐝</span>这个月还没有记录，点右上角「记一笔」开始</div>`;
  }
  const groups = new Map();
  for (const tx of txs) {
    if (!groups.has(tx.occurred_on)) groups.set(tx.occurred_on, []);
    groups.get(tx.occurred_on).push(tx);
  }
  return Array.from(groups.entries()).map(([date, list]) => {
    const expense = list.filter((t) => t.kind === 'expense').reduce((s, t) => s + t.amount_cents, 0);
    const income = list.filter((t) => t.kind === 'income').reduce((s, t) => s + t.amount_cents, 0);
    const parts = [];
    if (expense) parts.push('支出 ' + fmtMoney(expense));
    if (income) parts.push('收入 ' + fmtMoney(income));
    return `<div class="tx-group">
      <div class="tx-group-head">
        <span>${Number(date.slice(5, 7))} 月 ${Number(date.slice(8, 10))} 日 · ${weekdayOf(date)}</span>
        <span class="tx-group-total">${parts.join(' · ')}</span>
      </div>
      ${list.map(txRowHTML).join('')}
    </div>`;
  }).join('');
}

function renderOverview() {
  const { expense_cents, income_cents, count } = state.summary;
  const balance = income_cents - expense_cents;
  return `
    <div class="stat-grid">
      <div class="card stat-card hero-card">
        <div class="stat-label">${monthLabel(state.month)}支出</div>
        <div class="stat-value expense">${fmtMoney(expense_cents)}</div>
        <div class="stat-note">共 ${count} 笔记录 · 日均 ${fmtMoney(count ? Math.round(expense_cents / 30) : 0)}</div>
      </div>
      <div class="card stat-card">
        <div class="stat-label">本月收入</div>
        <div class="stat-value income small">${fmtMoney(income_cents)}</div>
        <div class="stat-note">${count ? '已记录 ' + count + ' 笔' : '还没有记录'}</div>
      </div>
      <div class="card stat-card">
        <div class="stat-label">本月结余</div>
        <div class="stat-value small" style="color:${balance >= 0 ? 'var(--ok)' : 'var(--bad)'}">${balance >= 0 ? '+' : '−'}${fmtMoney(Math.abs(balance)).slice(1)}</div>
        <div class="stat-note">${balance >= 0 ? '收大于支，继续保持' : '支出超过收入'}</div>
      </div>
    </div>

    <div class="grid-2" style="margin-bottom:16px">
      <div class="card">
        <div class="card-head"><span class="card-title">支出构成</span><span class="card-sub">${monthLabel(state.month)}</span></div>
        <div class="donut-wrap">
          ${donutSVG(state.breakdown, expense_cents, '本月支出')}
          <div class="legend">${legendHTML(state.breakdown, expense_cents)}</div>
        </div>
      </div>
      <div class="card">
        <div class="card-head"><span class="card-title">近 6 个月</span><span class="card-sub">支出 / 收入</span></div>
        ${trendHTML(state.trend)}
      </div>
    </div>

    <div class="card">
      <div class="card-head"><span class="card-title">最近流水</span><button class="ghost-btn" data-goto="transactions">查看全部</button></div>
      ${state.txs.length ? groupTxHTML(state.txs.slice(0, 8)) : groupTxHTML([])}
    </div>`;
}

function renderTransactions() {
  const cats = state.boot.categories;
  const accounts = state.boot.accounts;
  const f = state.filters;
  return `
    <div class="filter-bar">
      <div class="chips">
        <button class="chip ${f.kind === 'all' ? 'active' : ''}" data-kind="all">全部</button>
        <button class="chip ${f.kind === 'expense' ? 'active' : ''}" data-kind="expense">支出</button>
        <button class="chip ${f.kind === 'income' ? 'active' : ''}" data-kind="income">收入</button>
      </div>
      <div class="filters-right">
        <select class="select" id="filter-cat">
          <option value="">全部分类</option>
          ${cats.map((c) => `<option value="${c.id}" ${f.category_id === c.id ? 'selected' : ''}>${esc(c.icon)} ${esc(c.name)}</option>`).join('')}
        </select>
        <select class="select" id="filter-acc">
          <option value="">全部账户</option>
          ${accounts.map((a) => `<option value="${a.id}" ${f.account_id === a.id ? 'selected' : ''}>${esc(a.name)}</option>`).join('')}
        </select>
        <span class="hint">${state.txs.length} 笔</span>
      </div>
    </div>
    <div class="card">${groupTxHTML(state.txs)}</div>`;
}

function renderStats() {
  const { expense_cents, income_cents } = state.summary;
  return `
    <div class="card" style="margin-bottom:16px">
      <div class="card-head"><span class="card-title">近 12 个月趋势</span><span class="card-sub">${monthLabel(state.month)}</span></div>
      ${trendHTML(state.trend)}
    </div>
    <div class="grid-2">
      <div class="card">
        <div class="card-head"><span class="card-title">支出分类排行</span><span class="card-sub">${fmtMoney(expense_cents)}</span></div>
        ${rankHTML(state.breakdown, expense_cents)}
      </div>
      <div class="card">
        <div class="card-head"><span class="card-title">收入分类排行</span><span class="card-sub">${fmtMoney(income_cents)}</span></div>
        ${rankHTML(state.incomeBreakdown || [], income_cents)}
      </div>
    </div>`;
}

function renderAccounts() {
  const total = state.balances.reduce((s, a) => s + a.balance_cents, 0);
  const cards = state.balances.map((account) => `
    <div class="card account-card" data-account="${account.id}">
      <div class="account-top">
        <div class="account-icon" style="background:${account.color}1f">${esc(account.icon)}</div>
        <div>
          <div class="account-name">${esc(account.name)}</div>
          <div class="account-kind">${accountKindLabel(account.kind)}</div>
        </div>
      </div>
      <div class="account-balance ${account.balance_cents < 0 ? 'negative' : ''}">${fmtMoney(account.balance_cents)}</div>
    </div>`).join('');

  return `
    <div class="card" style="margin-bottom:16px;display:flex;align-items:center;justify-content:space-between">
      <div>
        <div class="stat-label">净资产合计</div>
        <div class="stat-value small" style="margin-top:4px">${fmtMoney(total)}</div>
      </div>
      <div class="row-gap">
        <button class="ghost-btn" id="manage-cats">管理分类</button>
        <button class="primary-btn" id="add-account">＋ 添加账户</button>
      </div>
    </div>
    <div class="account-grid">${cards}</div>`;
}

function accountKindLabel(kind) {
  return ({ cash: '现金', ewallet: '电子钱包', bank: '银行卡', credit: '信用卡', other: '其他' })[kind] || kind;
}

function renderSettings() {
  const theme = localStorage.getItem('miji.theme') || 'system';
  return `
    <div class="settings-block">
      <div class="card">
        <div class="card-head"><span class="card-title">外观</span></div>
        <div class="setting-row">
          <div><div class="setting-name">主题</div><div class="setting-desc">跟随系统或手动切换</div></div>
          <div class="seg" id="theme-seg">
            <button data-mode="light" class="${theme === 'light' ? 'active' : ''}">浅色</button>
            <button data-mode="dark" class="${theme === 'dark' ? 'active' : ''}">深色</button>
            <button data-mode="system" class="${theme === 'system' ? 'active' : ''}">跟随系统</button>
          </div>
        </div>
      </div>

      <div class="card">
        <div class="card-head"><span class="card-title">项目</span><span class="card-sub">分项目记账</span></div>
        <div class="setting-row">
          <div>
            <div class="setting-name">项目管理</div>
            <div class="setting-desc">当前：${esc(currentLedger() ? currentLedger().name : '全部项目')} · 共 ${state.ledgers.length} 个项目</div>
          </div>
          <button class="ghost-btn" id="manage-ledgers">管理项目</button>
        </div>
      </div>

      <div class="card">
        <div class="card-head"><span class="card-title">数据</span><span class="card-sub">全部保存在本机</span></div>
        <div class="setting-row">
          <div>
            <div class="setting-name">导出 CSV</div>
            <div class="setting-desc">全部流水导出到数据目录，可用 Excel 打开</div>
          </div>
          <button class="ghost-btn" id="export-btn">导出</button>
        </div>
        <div class="setting-row">
          <div>
            <div class="setting-name">导入 CSV</div>
            <div class="setting-desc">支持表头：日期, 类型, 分类, 金额, 账户, 备注</div>
          </div>
          <button class="ghost-btn" id="import-btn">选择文件</button>
          <input type="file" id="import-file" accept=".csv,text/csv" hidden />
        </div>
        <div class="setting-row">
          <div style="min-width:0">
            <div class="setting-name">数据目录</div>
            <div class="setting-desc mono" id="data-dir">${esc(state.boot.data_dir)}</div>
          </div>
          <button class="ghost-btn" id="reveal-btn">打开</button>
        </div>
      </div>

      <div class="card">
        <div class="card-head"><span class="card-title">关于</span></div>
        <div class="setting-row">
          <div>
            <div class="setting-name">蜜记 MiJi v${esc(state.boot.version)}</div>
            <div class="setting-desc">Tauri 2 + 系统 WebView2 + 本地 SQLite，单文件桌面应用。<br />
            界面风格参考 BeeCount（蜜蜂记账），仅作个人使用。</div>
          </div>
        </div>
      </div>
    </div>`;
}

/* ------------------------------------------------------------------ render */

async function refresh() {
  const view = $('#view');
  view.innerHTML = '<div class="empty">加载中…</div>';
  try {
    if (state.view === 'overview') { await loadOverview(); view.innerHTML = renderOverview(); }
    else if (state.view === 'transactions') { await loadTransactions(); view.innerHTML = renderTransactions(); }
    else if (state.view === 'stats') { await loadStats(); view.innerHTML = renderStats(); }
    else if (state.view === 'accounts') { await loadAccounts(); view.innerHTML = renderAccounts(); }
    else if (state.view === 'settings') { view.innerHTML = renderSettings(); }
  } catch (error) {
    view.innerHTML = `<div class="empty">出错了：${esc(String(error))}</div>`;
  }
}

/* ------------------------------------------------------------------ modals */

function openTxModal(tx) {
  const isEdit = Boolean(tx);
  let kind = tx ? tx.kind : 'expense';
  let categoryId = tx ? tx.category_id : '';
  let accountId = tx ? tx.account_id : (state.boot.accounts[0] || {}).id;
  const fallbackLedger = (state.ledgers[0] || {}).id || '';
  const ledgerId = tx ? tx.ledger_id : (state.ledgerId || fallbackLedger);
  const date = tx ? tx.occurred_on : state.boot.today;

  const close = openModal(`
    <div class="sheet-head">
      <div class="sheet-title">${isEdit ? '编辑这一笔' : '记一笔'}</div>
      <button class="sheet-close">×</button>
    </div>
    <div class="kind-toggle" id="kind-toggle">
      <button data-kind="expense" class="${kind === 'expense' ? 'active expense' : ''}">支出</button>
      <button data-kind="income" class="${kind === 'income' ? 'active income' : ''}">收入</button>
    </div>
    <input class="amount-input" id="tx-amount" inputmode="decimal" placeholder="0.00"
      value="${tx ? (tx.amount_cents / 100).toFixed(2) : ''}" />
    <div class="field">
      <div class="field-label">项目</div>
      <select class="field-input" id="tx-ledger">
        ${state.ledgers.map((item) => `<option value="${item.id}" ${item.id === ledgerId ? 'selected' : ''}>${esc(item.icon)} ${esc(item.name)}</option>`).join('')}
      </select>
    </div>
    <div class="field">
      <div class="field-label">分类</div>
      <div class="category-grid" id="cat-grid"></div>
    </div>
    <div class="field">
      <div class="field-label">账户</div>
      <div class="pick-chips" id="acc-chips"></div>
    </div>
    <div class="field" style="display:grid;grid-template-columns:1fr 1fr;gap:10px">
      <div>
        <div class="field-label">日期</div>
        <input type="date" class="field-input" id="tx-date" value="${date}" />
      </div>
      <div>
        <div class="field-label">备注</div>
        <input class="field-input" id="tx-note" placeholder="可选" value="${esc(tx ? tx.note : '')}" />
      </div>
    </div>
    <div class="sheet-actions">
      ${isEdit ? '<button class="btn-danger" id="tx-del">删除</button>' : ''}
      <button class="btn-secondary" id="tx-cancel">取消</button>
      <button class="primary-btn" id="tx-save">保存</button>
    </div>`);

  const root = $('#modal-root');

  function paintCategories() {
    const cats = state.boot.categories.filter((c) => c.kind === kind);
    if (!cats.some((c) => c.id === categoryId)) categoryId = cats[0] ? cats[0].id : '';
    $('#cat-grid', root).innerHTML = cats.map((c) => `
      <button class="cat-btn ${c.id === categoryId ? 'active' : ''}" data-cat="${c.id}">
        <span class="ico">${esc(c.icon)}</span>${esc(c.name)}
      </button>`).join('');
  }

  function paintAccounts() {
    $('#acc-chips', root).innerHTML = state.boot.accounts.map((a) => `
      <button class="pick-chip ${a.id === accountId ? 'active' : ''}" data-acc="${a.id}">
        ${esc(a.icon)} ${esc(a.name)}
      </button>`).join('');
  }

  paintCategories();
  paintAccounts();
  setTimeout(() => $('#tx-amount', root).focus(), 30);

  $('#kind-toggle', root).addEventListener('click', (event) => {
    const button = event.target.closest('[data-kind]');
    if (!button) return;
    kind = button.dataset.kind;
    $$('#kind-toggle button', root).forEach((b) => {
      b.classList.toggle('active', b.dataset.kind === kind);
      b.classList.toggle('expense', b.dataset.kind === 'expense' && b.dataset.kind === kind);
      b.classList.toggle('income', b.dataset.kind === 'income' && b.dataset.kind === kind);
    });
    paintCategories();
  });

  $('#cat-grid', root).addEventListener('click', (event) => {
    const button = event.target.closest('[data-cat]');
    if (!button) return;
    categoryId = button.dataset.cat;
    paintCategories();
  });

  $('#acc-chips', root).addEventListener('click', (event) => {
    const button = event.target.closest('[data-acc]');
    if (!button) return;
    accountId = button.dataset.acc;
    paintAccounts();
  });

  $('#tx-cancel', root).onclick = close;

  if (isEdit) {
    $('#tx-del', root).onclick = async () => {
      const ok = await confirmDialog('删除这一笔？', '删除后不可恢复。');
      if (!ok) return;
      await invoke('delete_transaction', { id: tx.id });
      close();
      toast('已删除');
      await refresh();
    };
  }

  $('#tx-save', root).onclick = async () => {
    const cents = parseAmountToCents($('#tx-amount', root).value);
    if (cents <= 0) { toast('请输入金额', 'error'); return; }
    if (!categoryId) { toast('请选择分类', 'error'); return; }
    const payload = {
      id: tx ? tx.id : null,
      ledger_id: $('#tx-ledger', root).value || ledgerId,
      kind,
      amount_cents: cents,
      occurred_on: $('#tx-date', root).value || state.boot.today,
      note: $('#tx-note', root).value.trim(),
      category_id: categoryId,
      account_id: accountId,
    };
    try {
      await invoke('save_transaction', { input: payload });
      close();
      toast(isEdit ? '已更新' : '记好了');
      await refresh();
    } catch (error) {
      toast(String(error), 'error');
    }
  };
}

function openAccountModal(account) {
  const isEdit = Boolean(account);
  let icon = account ? account.icon : '💳';
  let color = account ? account.color : '#F59E0B';
  const kind = account ? account.kind : 'cash';

  const close = openModal(`
    <div class="sheet-head"><div class="sheet-title">${isEdit ? '编辑账户' : '添加账户'}</div><button class="sheet-close">×</button></div>
    <div class="field">
      <div class="field-label">名称</div>
      <input class="field-input" id="acc-name" value="${esc(account ? account.name : '')}" placeholder="例如：招商银行" />
    </div>
    <div class="field">
      <div class="field-label">类型</div>
      <select class="field-input" id="acc-kind">
        <option value="cash" ${kind === 'cash' ? 'selected' : ''}>现金</option>
        <option value="ewallet" ${kind === 'ewallet' ? 'selected' : ''}>电子钱包</option>
        <option value="bank" ${kind === 'bank' ? 'selected' : ''}>银行卡</option>
        <option value="credit" ${kind === 'credit' ? 'selected' : ''}>信用卡</option>
        <option value="other" ${kind === 'other' ? 'selected' : ''}>其他</option>
      </select>
    </div>
    <div class="field" style="display:grid;grid-template-columns:1fr 1fr;gap:10px">
      <div>
        <div class="field-label">图标（一个 emoji）</div>
        <input class="field-input" id="acc-icon" value="${esc(icon)}" maxlength="4" />
      </div>
      <div>
        <div class="field-label">颜色</div>
        <input class="field-input" id="acc-color" type="color" value="${esc(color)}" style="height:41px;padding:4px" />
      </div>
    </div>
    <div class="field">
      <div class="field-label">初始余额（元）</div>
      <input class="field-input" id="acc-balance" inputmode="decimal"
        value="${account ? (account.initial_balance_cents / 100).toFixed(2) : '0.00'}" />
    </div>
    <div class="sheet-actions">
      ${isEdit ? '<button class="btn-danger" id="acc-del">删除</button>' : ''}
      <button class="btn-secondary" id="acc-cancel">取消</button>
      <button class="primary-btn" id="acc-save">保存</button>
    </div>`);

  const root = $('#modal-root');
  $('#acc-cancel', root).onclick = close;

  if (isEdit) {
    $('#acc-del', root).onclick = async () => {
      if (!(await confirmDialog('删除账户？', '账户下如果有流水会删除失败。'))) return;
      try {
        await invoke('delete_account', { id: account.id });
        close();
        toast('已删除');
        state.boot = await invoke('bootstrap');
        await refresh();
      } catch (error) {
        toast(String(error), 'error');
      }
    };
  }

  $('#acc-save', root).onclick = async () => {
    const name = $('#acc-name', root).value.trim();
    if (!name) { toast('请填写账户名称', 'error'); return; }
    try {
      await invoke('save_account', {
        input: {
          id: account ? account.id : null,
          name,
          kind: $('#acc-kind', root).value,
          icon: $('#acc-icon', root).value.trim() || '💳',
          color: $('#acc-color', root).value,
          initial_balance_cents: parseAmountToCents($('#acc-balance', root).value),
        },
      });
      close();
      toast('已保存');
      state.boot = await invoke('bootstrap');
      await refresh();
    } catch (error) {
      toast(String(error), 'error');
    }
  };
}

function openCategoryManager() {
  let kind = 'expense';
  const close = openModal(`
    <div class="sheet-head"><div class="sheet-title">分类管理</div><button class="sheet-close">×</button></div>
    <div class="chips" id="cat-kind" style="margin-bottom:14px">
      <button class="chip active" data-kind="expense">支出分类</button>
      <button class="chip" data-kind="income">收入分类</button>
    </div>
    <div id="cat-list"></div>
    <div class="field" style="display:grid;grid-template-columns:52px 1fr 44px auto;gap:8px;align-items:end">
      <div><div class="field-label">图标</div><input class="field-input" id="new-icon" value="✨" maxlength="4" /></div>
      <div><div class="field-label">新分类名称</div><input class="field-input" id="new-name" placeholder="例如：宠物" /></div>
      <div><div class="field-label">颜色</div><input class="field-input" id="new-color" type="color" value="#F59E0B" style="height:41px;padding:3px" /></div>
      <div><button class="ghost-btn" id="new-add" style="height:41px">添加</button></div>
    </div>`);

  const root = $('#modal-root');

  function paint() {
    const items = state.boot.categories.filter((c) => c.kind === kind);
    $('#cat-list', root).innerHTML = items.map((c) => `
      <div class="setting-row" style="padding:10px 0">
        <div class="row-gap" style="gap:8px">
          <span style="font-size:17px">${esc(c.icon)}</span>
          <span>${esc(c.name)}</span>
          <span class="hint">${c.usage} 笔</span>
        </div>
        <button class="ghost-btn" data-del-cat="${c.id}" style="color:var(--bad)">删除</button>
      </div>`).join('') || '<div class="empty">还没有分类</div>';
    $('#cat-kind', root).querySelectorAll('[data-kind]').forEach((b) => {
      b.classList.toggle('active', b.dataset.kind === kind);
    });
  }

  paint();

  $('#cat-kind', root).addEventListener('click', (event) => {
    const button = event.target.closest('[data-kind]');
    if (!button) return;
    kind = button.dataset.kind;
    paint();
  });

  $('#cat-list', root).addEventListener('click', async (event) => {
    const button = event.target.closest('[data-del-cat]');
    if (!button) return;
    if (!(await confirmDialog('删除分类？', '分类下有流水时会删除失败。'))) return;
    try {
      await invoke('delete_category', { id: button.dataset.delCat });
      state.boot = await invoke('bootstrap');
      paint();
      toast('已删除');
    } catch (error) {
      toast(String(error), 'error');
    }
  });

  $('#new-add', root).onclick = async () => {
    const name = $('#new-name', root).value.trim();
    if (!name) { toast('请填写分类名称', 'error'); return; }
    try {
      await invoke('save_category', {
        input: {
          id: null,
          name,
          kind,
          icon: $('#new-icon', root).value.trim() || '✨',
          color: $('#new-color', root).value,
        },
      });
      $('#new-name', root).value = '';
      state.boot = await invoke('bootstrap');
      paint();
      toast('已添加');
    } catch (error) {
      toast(String(error), 'error');
    }
  };
}

/* ------------------------------------------------------------------ binding */

function bindChrome() {
  $('#ledger-switch').onclick = () => openLedgerModal();
  $('#nav').addEventListener('click', (event) => {
    const button = event.target.closest('[data-view]');
    if (!button) return;
    $$('#nav .nav-item').forEach((b) => b.classList.toggle('active', b === button));
    state.view = button.dataset.view;
    refresh();
  });

  $('#prev-month').onclick = () => { state.month = shiftMonth(state.month, -1); updateMonthLabel(); refresh(); };
  $('#next-month').onclick = () => { state.month = shiftMonth(state.month, 1); updateMonthLabel(); refresh(); };
  $('#today-btn').onclick = () => { state.month = state.boot.today.slice(0, 7); updateMonthLabel(); refresh(); };
  $('#add-btn').onclick = () => openTxModal(null);

  let searchTimer = null;
  $('#search').addEventListener('input', (event) => {
    clearTimeout(searchTimer);
    const value = event.target.value.trim();
    searchTimer = setTimeout(() => {
      state.filters.keyword = value;
      if (state.view !== 'transactions') {
        state.view = 'transactions';
        $$('#nav .nav-item').forEach((b) => b.classList.toggle('active', b.dataset.view === 'transactions'));
      }
      refresh();
    }, 220);
  });

  document.addEventListener('keydown', (event) => {
    if (event.key === 'Escape') { $('#modal-root').innerHTML = ''; }
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'n') {
      event.preventDefault();
      openTxModal(null);
    }
  });
}

function updateMonthLabel() {
  $('#month-label').textContent = monthLabel(state.month);
}

function bindView() {
  const view = $('#view');

  view.addEventListener('click', (event) => {
    const row = event.target.closest('[data-tx]');
    if (row) {
      const tx = state.txs.find((t) => t.id === row.dataset.tx);
      if (tx) openTxModal(tx);
      return;
    }
    const goto = event.target.closest('[data-goto]');
    if (goto) {
      state.view = goto.dataset.goto;
      $$('#nav .nav-item').forEach((b) => b.classList.toggle('active', b.dataset.view === state.view));
      refresh();
      return;
    }
    const kindChip = event.target.closest('[data-kind]');
    if (kindChip && view.contains(kindChip)) {
      state.filters.kind = kindChip.dataset.kind;
      refresh();
      return;
    }
    const accountCard = event.target.closest('[data-account]');
    if (accountCard) {
      const account = state.boot.accounts.find((a) => a.id === accountCard.dataset.account);
      if (account) openAccountModal(account);
      return;
    }
    if (event.target.closest('#add-account')) { openAccountModal(null); return; }
    if (event.target.closest('#manage-cats')) { openCategoryManager(); return; }
    if (event.target.closest('#manage-ledgers')) { openLedgerModal(); return; }

    const themeButton = event.target.closest('#theme-seg [data-mode]');
    if (themeButton) {
      applyTheme(themeButton.dataset.mode);
      $$('#theme-seg button').forEach((b) => b.classList.toggle('active', b === themeButton));
      return;
    }
    if (event.target.closest('#export-btn')) {
      invoke('export_csv', { ledger_id: state.ledgerId })
        .then((path) => toast('已导出：' + path))
        .catch((e) => toast(String(e), 'error'));
      return;
    }
    if (event.target.closest('#import-btn')) {
      $('#import-file').click();
      return;
    }
    if (event.target.closest('#reveal-btn')) {
      invoke('reveal_data_dir').catch((e) => toast(String(e), 'error'));
      return;
    }
  });

  view.addEventListener('change', (event) => {
    if (event.target.id === 'filter-cat') { state.filters.category_id = event.target.value; refresh(); }
    if (event.target.id === 'filter-acc') { state.filters.account_id = event.target.value; refresh(); }
    if (event.target.id === 'import-file') {
      const file = event.target.files[0];
      if (!file) return;
      const reader = new FileReader();
      reader.onload = async () => {
        try {
          const result = await invoke('import_csv', {
            ledger_id: state.ledgerId || (state.ledgers[0] || {}).id || null,
            text: String(reader.result),
          });
          toast(`导入完成：新增 ${result.imported} 笔，跳过 ${result.skipped} 行`);
          if (result.created_categories || result.created_accounts) {
            state.boot = await invoke('bootstrap');
          }
          await refresh();
        } catch (error) {
          toast(String(error), 'error');
        } finally {
          event.target.value = '';
        }
      };
      reader.readAsText(file, 'utf-8');
    }
  });
}

/* ------------------------------------------------------------------ boot */

async function init() {
  applyTheme(localStorage.getItem('miji.theme') || 'system');
  try {
    state.boot = await invoke('bootstrap');
  } catch (error) {
    document.body.innerHTML = `<div style="padding:40px;font-family:system-ui">启动失败：${esc(String(error))}</div>`;
    return;
  }
  $('#brand-ver').textContent = state.boot.version;
  state.ledgers = state.boot.ledgers || [];
  const savedLedger = localStorage.getItem('miji.ledger');
  if (savedLedger === 'all') {
    state.ledgerId = null;
  } else if (savedLedger && state.ledgers.some((item) => item.id === savedLedger)) {
    state.ledgerId = savedLedger;
  } else {
    state.ledgerId = (state.ledgers[0] || {}).id || null;
  }
  updateLedgerUI();
  state.month = state.boot.today.slice(0, 7);
  updateMonthLabel();
  bindChrome();
  bindView();
  await refresh();
}

init();
