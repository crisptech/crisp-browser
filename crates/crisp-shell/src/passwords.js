// Runs in every page's main frame in a world of its own: the page can neither see these names nor
// change what they use, only the document itself. It tells Crisp when there is a sign-in form and
// what was typed into one that was sent, and fills in what Crisp answers after the user's click.
// The rules that matter for safety (which site gets what) are in browser.rs, not here.
(() => {
  'use strict';
  const here = ['localhost', '127.0.0.1', '[::1]'].includes(location.hostname);
  if (!['https:', 'http:'].includes(location.protocol)) return;

  const send = (...parts) => webkit.messageHandlers.crisp.postMessage(parts.join('\n'));
  // Fields that were passwords once: a "show password" button turns them into text.
  const known = new WeakSet();
  const isPassword = (e) => (e.type === 'password' || known.has(e)) && !/\b(one-time-code|cc-)/.test(e.autocomplete);
  const shown = (e) => {
    if (!e.isConnected || e.disabled) return false;
    const r = e.getBoundingClientRect();
    return r.width > 1 && r.height > 1 && getComputedStyle(e).visibility === 'visible';
  };
  const inputs = () => [...document.querySelectorAll('input')];

  // A page that wants a password: Crisp says so when it does not know the site. Only there does it also look at what
  // is typed, to warn about a password that belongs to another site. The page's form is left alone.
  let asked = false, watched = false, typing = 0;
  const asks = () => {
    if (asked || !inputs().some((e) => isPassword(e) && shown(e))) return;
    asked = true;
    send('asks').then((answer) => { watched = answer === 'watch'; });
  };
  // The warning can be seen by the page, which gets smaller. So only what the user put into the field counts: with a value
  // of its own a page could try out passwords. Its own typing commands make trusted input events, but no trusted keys.
  const keyed = new WeakMap();
  const key = (e, text) => {
    if (!e.isTrusted || !(e.target instanceof HTMLInputElement) || !isPassword(e.target)) return;
    keyed.set(e.target, ((keyed.get(e.target) ?? '') + text).slice(-500));
  };
  addEventListener('keypress', (e) => key(e, String.fromCodePoint(e.charCode)), true);
  addEventListener('paste', (e) => key(e, e.clipboardData?.getData('text/plain') ?? ''), true);
  const byUser = (field) => {
    const left = [...keyed.get(field) ?? ''];
    return [...field.value].every((c) => { const at = left.indexOf(c); if (at >= 0) left.splice(at, 1); return at >= 0; });
  };
  addEventListener('input', (e) => {
    const field = e.target;
    if (!watched || !(field instanceof HTMLInputElement) || !isPassword(field)) return;
    clearTimeout(typing);
    typing = setTimeout(() => send('typing', byUser(field) ? field.value : ''), 300);
  }, true);
  // Back to a page that was kept: what Crisp knew of it went when it did.
  addEventListener('pageshow', (e) => { if (e.persisted) asked = watched = false; });

  if (location.protocol === 'http:' && !here) {
    // Nothing is saved or filled in on pages without encryption.
    for (const type of ['DOMContentLoaded', 'pageshow', 'focusin', 'click']) addEventListener(type, () => { for (const ms of [0, 1000, 3000]) setTimeout(asks, ms); }, true);
    return;
  }

  // The user name that goes with a password field: the text field before it, or one marked as such.
  const userField = (all, password, usable) => {
    const text = all.filter((e) => ['text', 'email', 'tel'].includes(e.type) && !known.has(e) && shown(e) && usable(e));
    const before = text.filter((e) => e.compareDocumentPosition(password) & Node.DOCUMENT_POSITION_FOLLOWING);
    const marked = (e) => /\busername\b/.test(e.autocomplete);
    return before.findLast(marked) ?? before.at(-1) ?? all.find((e) => marked(e) && !isPassword(e) && usable(e));
  };

  // What was typed into the fields of a form (null: the fields outside any form).
  const typed = (form) => {
    const all = inputs().filter((e) => e.form === form);
    const filled = all.filter((e) => isPassword(e) && shown(e) && e.value);
    if (!filled.length) return null;
    // Old, new, new again: the last one is the one to keep.
    const field = filled.find((e) => /\bnew-password\b/.test(e.autocomplete)) ?? filled.at(-1);
    // Whether the form is one for a new password.
    const change = filled.length > 1 || /\bnew-password\b/.test(field.autocomplete) ? 'change' : '';
    return { field, change, user: userField(all, filled[0], (e) => e.value)?.value ?? '' };
  };

  // A page can send its form as often as it likes; only one soon after a key or click counts.
  let acted = -Infinity;
  for (const type of ['keydown', 'mousedown', 'click']) addEventListener(type, (e) => { if (e.isTrusted) acted = performance.now(); }, true);
  addEventListener('submit', (e) => {
    const t = e.isTrusted && performance.now() - acted < 10000 && typed(e.target);
    if (t) { acted = -Infinity; send('used', t.change, t.user, t.field.value); }
  }, true);

  // Sign-ins without a form's submit: a button or Enter may have sent it. Crisp only asks when
  // another page comes or the password field goes away.
  let watching = 0;
  const maybe = (form) => {
    const t = typed(form);
    if (!t) return;
    send('maybe', t.change, t.user, t.field.value);
    clearInterval(watching);
    let left = 20;
    watching = setInterval(() => {
      const gone = !shown(t.field);
      if (gone) { send('gone'); lookSoon(); }
      if (gone || --left === 0) clearInterval(watching);
    }, 500);
  };
  addEventListener('click', (e) => {
    const button = e.isTrusted && e.target.closest?.('button, input[type=button], input[type=submit], input[type=image], [role=button]');
    if (button) maybe(button.closest('form') ?? inputs().find((f) => isPassword(f) && f.value)?.form ?? null);
  }, true);
  addEventListener('keydown', (e) => {
    if (e.isTrusted && e.key === 'Enter' && e.target instanceof HTMLInputElement && isPassword(e.target)) maybe(e.target.form);
  }, true);

  // Filling. The answer to 'form' comes when the user wants it filled, and only to this document.
  const signIn = () => inputs().find((e) => {
    if (!isPassword(e) || e.readOnly || /\bnew-password\b/.test(e.autocomplete) || !shown(e)) return false;
    const to = e.form?.getAttribute('action');
    return here || !to || new URL(to, document.baseURI).protocol === 'https:';
  });
  const put = (e, value) => {
    e.focus();
    e.value = value;
    e.dispatchEvent(new Event('input', { bubbles: true }));
    e.dispatchEvent(new Event('change', { bubbles: true }));
  };
  const pause = () => new Promise((done) => setTimeout(done, 50));
  const fill = async (answer) => {
    const [site, user, password] = answer.split('\n');
    const field = signIn();
    if (location.origin !== site || !field) return;
    const name = userField(inputs().filter((e) => e.form === field.form), field, (e) => !e.readOnly);
    // One at a time: a page that draws itself anew after each change can undo two at once.
    if (name && user) { put(name, user); await pause(); }
    put(field, password);
    if (name && user) { await pause(); if (name.value !== user) { put(name, user); field.focus(); } }
  };
  let waiting = false, filled = false, refused = 0, gone = false;
  const look = () => {
    asks();
    const field = signIn();
    if (field) known.add(field);
    if (waiting && !field && !gone) { gone = true; send('noform'); }
    if (waiting || !field || refused > 5) return;
    waiting = true;
    send(filled ? 'again' : 'form').then(async (answer) => {
      const expected = gone;
      waiting = gone = false;
      if (typeof answer !== 'string') return void (expected ? lookSoon() : refused++);
      filled = true;
      await fill(answer);
      look();
    });
  };
  let soon = 0;
  const lookSoon = () => {
    soon ||= setTimeout(() => {
      soon = 0;
      try { look(); } catch { /* an address in the page that is none */ }
    }, 300);
  };
  // Not a MutationObserver: watching every change made building a page up to 6% slower. A form that a page
  // puts up later gets the keyboard or comes after a click.
  addEventListener('focusin', (e) => {
    if (!(e.target instanceof HTMLInputElement)) return;
    if (e.target.type === 'password') known.add(e.target);
    lookSoon();
  }, true);
  addEventListener('click', (e) => { if (e.isTrusted) for (const ms of [300, 1500]) setTimeout(lookSoon, ms); }, true);
  addEventListener('DOMContentLoaded', lookSoon);
  addEventListener('pageshow', (e) => {
    refused = 0;
    // Back to a page that was kept: its question was dropped when it went.
    if (e.persisted) waiting = filled = gone = false;
    for (const ms of [0, 1000, 3000, 6000]) setTimeout(lookSoon, ms);
  });
})();
