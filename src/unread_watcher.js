// WorkHub: theo dõi thư / tin nhắn mới trong Outlook và Teams.
(function () {
  if (window.__whWatchInstalled) return;
  window.__whWatchInstalled = true;
  const ID = '__APP_ID__';
  const send = msg => {
    try { if (window.ipc) window.ipc.postMessage(JSON.stringify(Object.assign({ id: ID }, msg))); } catch (e) {}
  };
  const popup = (title, opts) => send({ cmd: 'notif_popup', title: String(title || ''), body: String((opts && opts.body) || '') });

  // 1) Thông báo của trang: luôn coi là đã cấp quyền và chuyển cho WorkHub hiển thị.
  try {
    if (typeof window.Notification === 'function') {
      window.Notification = class AppNotification extends EventTarget {
        constructor(title, options) {
          super();
          const o = options || {};
          Object.assign(this, { title: String(title), body: o.body || '', tag: o.tag || '', data: o.data || null,
            icon: o.icon || '', onclick: null, onclose: null, onerror: null, onshow: null });
          popup(title, o);
          setTimeout(() => { const ev = new Event('show'); this.dispatchEvent(ev); if (this.onshow) this.onshow(ev); }, 0);
        }
        close() { const ev = new Event('close'); this.dispatchEvent(ev); if (this.onclose) this.onclose(ev); }
        static get permission() { return 'granted'; }
        static get maxActions() { return 0; }
        static requestPermission(cb) { if (cb) cb('granted'); return Promise.resolve('granted'); }
      };
    }
    if (window.ServiceWorkerRegistration && ServiceWorkerRegistration.prototype.showNotification) {
      ServiceWorkerRegistration.prototype.showNotification = function (title, options) {
        popup(title, options);
        return Promise.resolve();
      };
    }
    if (navigator.permissions && navigator.permissions.query) {
      const query = navigator.permissions.query.bind(navigator.permissions);
      navigator.permissions.query = d => d && d.name === 'notifications'
        ? Promise.resolve({ state: 'granted', onchange: null, addEventListener() {}, removeEventListener() {} })
        : query(d);
    }
  } catch (e) {}

  // Số chưa đọc chỉ lấy từ khung chính (iframe sẽ luôn báo 0).
  if (window.top !== window) return;

  let badge = null, lastCount = 0, zeroTimer = null;

  function outlookInbox() {
    const items = document.querySelectorAll('[role="treeitem"]');
    for (let i = 0; i < items.length && i < 60; i++) {
      const el = items[i];
      const tip = el.getAttribute('title') || el.getAttribute('aria-label') || '';
      const text = (el.textContent || '').replace(/[\uE000-\uF8FF]/g, '').trim();
      if (!/^(Hộp thư|Inbox)/i.test(text) && !/^(Hộp thư|Inbox)/i.test(tip)) continue;
      const unread = tip.match(/(\d+)\s*(unread|mục chưa đọc|chưa đọc)/i);
      if (unread) return parseInt(unread[1], 10);
      const tail = text.match(/(\d{1,5})\s*(unread|chưa đọc)?$/i);
      return tail ? parseInt(tail[1], 10) : 0;
    }
    return 0;
  }

  function readCount() {
    const m = (document.title || '').match(/[\(\[]\s*(\d+)\+?\s*[\)\]]/);
    if (m) return parseInt(m[1], 10);
    if (badge !== null) return badge;
    try { return ID === 'outlook' ? outlookInbox() : 0; } catch (e) { return 0; }
  }

  function emit(count) {
    if (count === lastCount) return;
    lastCount = count;
    send({ cmd: 'unread', count, title: document.title || '' });
  }

  function check() {
    const c = readCount();
    if (c === 0 && lastCount > 0) {
      // Tiêu đề Teams có lúc nhấp nháy: chỉ xóa số khi vẫn bằng 0 sau 4 giây.
      if (!zeroTimer) zeroTimer = setTimeout(() => { zeroTimer = null; emit(readCount()); }, 4000);
      return;
    }
    emit(c);
  }

  try {
    if (navigator.setAppBadge) {
      const set = navigator.setAppBadge.bind(navigator);
      navigator.setAppBadge = n => { badge = typeof n === 'number' ? n : 1; check(); return set(n); };
    }
    if (navigator.clearAppBadge) {
      const clear = navigator.clearAppBadge.bind(navigator);
      navigator.clearAppBadge = () => { badge = 0; check(); return clear(); };
    }
  } catch (e) {}

  function watchTitle() {
    if (!document.head) return;
    new MutationObserver(check).observe(document.head, { subtree: true, childList: true, characterData: true });
  }
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', watchTitle);
  else watchTitle();
  setInterval(check, 5000);
  setTimeout(check, 2000);
})();
