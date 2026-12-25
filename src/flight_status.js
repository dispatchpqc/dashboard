/* WorkHub: cột Trạng thái / OFP / GD cho bảng Lọc chuyến bay.
   Dùng chung biến toàn cục của dsp_asst.html (rawFlights, pibFlights, spFolderPath…). */
(function () {
  'use strict';
  const MIN = 60000;
  const SEEN_KEY = 'wh_airborne_v1';
  const docState = new Map();   // folderPath -> { ofp, gd }
  const liveState = new Map();  // key chuyến -> { at, ac }
  let seen = {};
  try { seen = JSON.parse(localStorage.getItem(SEEN_KEY) || '{}'); } catch (e) {}
  let filter = 'all';
  let polling = false;
  let checking = false;

  const body = document.getElementById('resultBody');
  const card = document.getElementById('resultCard');
  if (!body || !card) return;

  const bar = document.createElement('div');
  bar.className = 'wh-bar';
  bar.innerHTML =
    '<div class="wh-seg" role="group" aria-label="Lọc theo trạng thái">' +
      '<button type="button" data-f="all" class="on">Tất cả <b></b></button>' +
      '<button type="button" data-f="open">Chưa đáp <b></b></button>' +
      '<button type="button" data-f="landed">Đã đáp <b></b></button>' +
    '</div>' +
    '<span class="wh-note">Vị trí: adsb.lol · «theo lịch» = chưa có tín hiệu, ước tính theo giờ crewlist</span>' +
    '<button type="button" class="btn wh-check">Kiểm tra OFP &amp; GD</button>';
  card.insertBefore(bar, card.firstChild);

  const callsignOf = flt => {
    const s = String(flt || '').toUpperCase().replace(/[^A-Z0-9]/g, '');
    const num = s.replace(/^(SPQ|9G)(?=\d)/, '');
    return { callsign: 'SPQ' + num, number: num };
  };
  const rows = () => Array.from(body.querySelectorAll('tr.flight-row'));
  const keyOf = tr => tr.dataset.flt + '|' + tr.dataset.utc;

  /** Trả về { cls, text, landed, live, estimate, title } */
  function statusOf(tr, now) {
    const dep = Number(tr.dataset.utc || 0);
    if (!dep) return { cls: 'idle', text: 'Không rõ giờ', landed: false, estimate: true };
    const sta = Number(tr.dataset.sta || 0);
    const arr = sta || dep + 120 * MIN;
    const key = keyOf(tr);
    const rec = liveState.get(key);
    const ac = rec && now - rec.at < 4 * MIN ? rec.ac : null;
    const inWindow = now >= dep - 45 * MIN && now <= arr + 240 * MIN;
    if (ac && inWindow) {
      const ground = ac.alt_baro === 'ground';
      if (!ground) return { cls: 'air', text: 'Đang bay', landed: false, live: true,
        title: 'Tín hiệu ADS-B: ' + (ac.alt_baro || '?') + ' ft · ' + Math.round(ac.gs || 0) + ' kt' };
      if (seen[key] || now >= arr - 10 * MIN) return { cls: 'done', text: 'Đã đáp', landed: true, title: 'ADS-B: trên mặt đất' };
      return { cls: 'wait', text: 'Dưới đất', landed: false, title: 'ADS-B: đang ở mặt đất, chưa thấy cất cánh' };
    }
    if (seen[key] && now >= arr) return { cls: 'done', text: 'Đã đáp', landed: true, title: 'Đã thấy bay, nay hết tín hiệu sau giờ đến' };
    const noSta = sta ? '' : ' (file không có STA, tạm tính 2 giờ bay)';
    if (now < dep) return { cls: 'wait', text: 'Chưa bay', landed: false, title: 'Chưa đến STD' };
    if (now < arr + 15 * MIN) return { cls: 'air', text: 'Đang bay', landed: false, estimate: true, title: 'Ước tính theo lịch' + noSta };
    return { cls: 'done', text: 'Đã đáp', landed: true, estimate: true, title: 'Ước tính theo lịch, bấm để xem trên Flightradar24' + noSta };
  }

  function docCell(td, value) {
    const state = value === true ? 'yes' : value === false ? 'no' : '';
    if (td.dataset.state === state && td.firstChild) return;
    td.dataset.state = state;
    const label = state === 'yes' ? 'Có' : state === 'no' ? 'Thiếu' : 'Kiểm tra';
    const tip = state === 'yes' ? 'Xem trước, tải hoặc in' : 'Kiểm tra lại trên SharePoint';
    td.innerHTML = '<button type="button" class="wh-doc ' + (state || 'unknown') + '" title="' + tip + '">' + label + '</button>';
  }

  function paint() {
    const now = Date.now();
    let landed = 0, total = 0;
    for (const tr of rows()) {
      const st = statusOf(tr, now);
      total++;
      if (st.landed) landed++;
      const td = tr.querySelector('td.c-status');
      if (td) {
        const clickable = !st.landed || st.estimate;
        const html = '<button type="button" class="wh-status ' + st.cls + (st.estimate ? ' est' : '') + '"' +
          (clickable ? '' : ' disabled') + ' data-live="' + (st.live ? 1 : 0) + '" title="' + (st.title || '') +
          (clickable ? ' · Mở Flightradar24' : '') + '">' + st.text +
          (st.estimate ? '<small>theo lịch</small>' : st.live ? '<small>trực tiếp</small>' : '') + '</button>';
        if (td._html !== html) { td.innerHTML = html; td._html = html; }
      }
      const doc = docState.get(tr.dataset.folder) || {};
      const o = tr.querySelector('td.c-ofp'), g = tr.querySelector('td.c-gd');
      if (o) docCell(o, doc.ofp);
      if (g) docCell(g, doc.gd);
      tr.hidden = (filter === 'open' && st.landed) || (filter === 'landed' && !st.landed);
    }
    // Ẩn tiêu đề nhóm khi mọi chuyến trong nhóm đã bị lọc
    for (const head of body.querySelectorAll('tr.group-header')) {
      let el = head.nextElementSibling, visible = false;
      while (el && !el.classList.contains('group-header')) {
        if (el.classList.contains('flight-row') && !el.hidden) visible = true;
        if (el.classList.contains('sep-row')) { el.hidden = !visible; break; }
        el = el.nextElementSibling;
      }
      head.hidden = !visible;
    }
    const counts = { all: total, open: total - landed, landed };
    bar.querySelectorAll('.wh-seg button').forEach(b => { b.querySelector('b').textContent = counts[b.dataset.f]; });
  }

  async function poll() {
    if (polling) return;
    polling = true;
    try {
      const now = Date.now();
      const due = rows().filter(tr => {
        const dep = Number(tr.dataset.utc || 0);
        const arr = Number(tr.dataset.sta || 0) || dep + 120 * MIN;
        const rec = liveState.get(keyOf(tr));
        return dep && now >= dep - 30 * MIN && now <= arr + 180 * MIN && (!rec || now - rec.at > 55000);
      }).slice(0, 20);
      for (const tr of due) {
        const key = keyOf(tr);
        try {
          const r = await fetch('/api/live/' + callsignOf(tr.dataset.flt).callsign, { cache: 'no-store' });
          if (!r.ok) continue;
          const data = await r.json();
          const ac = (data.ac || [])[0] || null;
          liveState.set(key, { at: Date.now(), ac });
          if (ac && ac.alt_baro !== 'ground' && Date.now() >= Number(tr.dataset.utc) - 20 * MIN) {
            seen[key] = Date.now();
          }
        } catch (e) { /* mất mạng: dùng ước tính theo lịch */ }
        paint();
        await new Promise(res => setTimeout(res, 1100));
      }
      for (const k of Object.keys(seen)) if (Date.now() - seen[k] > 3 * 86400000) delete seen[k];
      try { localStorage.setItem(SEEN_KEY, JSON.stringify(seen)); } catch (e) {}
    } finally {
      polling = false;
    }
  }

  /* ---------- OFP / GD ---------- */
  function flightObj(tr) {
    const vn = new Date(Number(tr.dataset.vn));
    return {
      flt: tr.dataset.flt, folderPath: tr.dataset.folder,
      dep: tr.querySelector('td.c-dep .dep-only')?.textContent || '',
      arr: tr.querySelector('td.c-arr')?.textContent || '',
      localTime: formatTime(vn),
      ngayVN: new Date(vn.getFullYear(), vn.getMonth(), vn.getDate())
    };
  }

  function record(results) {
    for (const r of results || []) {
      let ofp = !!r.ofp, gd = !!r.gd;
      if (Array.isArray(r.files) && r.files.length) {
        const f = matchFlagsFromFileNames(r.files);
        ofp = f.hasOFP; gd = f.hasGD;
      }
      docState.set(r.folderPath, { ofp, gd });
    }
    paint();
  }

  // Kết quả kiểm tra ở trang PIB cũng được hiện ở đây.
  const originalApply = window.applySpResults;
  if (typeof originalApply === 'function') {
    window.applySpResults = function (results, opts) {
      record(results);
      return originalApply(results, opts);
    };
  }

  async function checkDocs(trs, btn) {
    if (checking || !trs.length) return;
    checking = true;
    const label = btn && btn.textContent;
    if (btn) { btn.disabled = true; btn.textContent = 'Đang kiểm tra…'; }
    try {
      await ensurePibBridge();
      if (!pibBridgeOnline) throw new Error('SharePoint Bridge chưa chạy (cổng 8765)');
      const res = await fetch('http://127.0.0.1:8765/sharepoint/check', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          siteUrl: SP_SITE, lib: SP_LIB, onlyMissing: false, maxWorkers: 12,
          flights: trs.map(flightObj).map(f => ({
            flt: f.flt, folderPath: f.folderPath, stdVn: f.localTime, ngay: formatDate(f.ngayVN), dep: f.dep, arr: f.arr
          }))
        })
      });
      const data = await res.json().catch(() => ({}));
      if (!res.ok) throw new Error(data.error || 'HTTP ' + res.status);
      record(data.results);
      showToast('Đã kiểm tra OFP/GD · ' + (data.results || []).length + ' chuyến', 'success');
    } catch (e) {
      showToast(String(e.message || e).slice(0, 110), 'info');
    } finally {
      checking = false;
      if (btn && btn.isConnected) { btn.disabled = false; btn.textContent = label; }
      paint();
    }
  }

  bar.querySelector('.wh-check').addEventListener('click', e => checkDocs(rows(), e.currentTarget));
  bar.querySelector('.wh-seg').addEventListener('click', e => {
    const b = e.target.closest('button[data-f]');
    if (!b) return;
    filter = b.dataset.f;
    bar.querySelectorAll('.wh-seg button').forEach(x => x.classList.toggle('on', x === b));
    paint();
  });

  body.addEventListener('click', e => {
    const status = e.target.closest('.wh-status');
    if (status) {
      const tr = status.closest('tr');
      const c = callsignOf(tr.dataset.flt);
      const live = status.dataset.live === '1';
      if (window.ipc) {
        window.ipc.postMessage(JSON.stringify({ cmd: 'open_flight', callsign: c.callsign, number: c.number, live }));
      } else {
        window.open(live ? 'https://www.flightradar24.com/' + c.callsign
          : 'https://www.flightradar24.com/data/flights/9g' + c.number.toLowerCase(), '_blank');
      }
      return;
    }
    const doc = e.target.closest('.wh-doc');
    if (doc) {
      const tr = doc.closest('tr');
      const type = doc.closest('td').classList.contains('c-ofp') ? 'ofp' : 'gd';
      if (doc.classList.contains('yes')) openPibActionModal(flightObj(tr), type);
      else checkDocs([tr], doc);
    }
  });

  new MutationObserver(() => { paint(); poll(); }).observe(body, { childList: true });
  setInterval(paint, 20000);
  setInterval(poll, 30000);

  window.__whSetTheme = theme => applyTheme(theme === 'dark');
  const wanted = new URLSearchParams(location.search).get('theme');
  if (wanted) window.__whSetTheme(wanted);
  paint();
})();
