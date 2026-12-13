'use strict';

const find = selector => document.querySelector(selector);
const login = find('#login');
const content = find('section');
const notice = find('#notice');
const action = find('aside form');
let deadline;
let generation = 0;

function clear(message) {
    ++generation;
    clearTimeout(deadline);
    content.hidden = true;
    content.removeAttribute('data-state');
    find('#title').textContent = '';
    find('ol').replaceChildren();
    find('#status').textContent = '';
    find('#detail').textContent = '';
    notice.textContent = message;
}

function render(view) {
    clear('');
    if (view.state === 'active') {
        const left = Date.parse(view.until) - Date.now();
        if (!(left > 0)) return clear('Updating your list…');
        deadline = setTimeout(() => clear('Updating your list…'), left);
    }
    content.dataset.state = view.state;
    find('#title').textContent = view.title;
    for (const [label, name, details, quantity] of view.rows) {
        const line = document.createElement('li');
        const description = document.createElement('div');
        for (const [tag, text, target] of [
            ['small', label, line], ['strong', name, description],
            ['p', details, description], ['span', quantity, line],
        ]) {
            const part = document.createElement(tag);
            part.textContent = text;
            target.append(part);
        }
        line.insertBefore(description, line.lastChild);
        find('ol').append(line);
    }
    find('#status').textContent = view.waiting ? 'Waiting for approval' : {
        none: 'Make it yours', active: 'Connected to OpenAngel', expired: 'Answer unavailable',
        cleared: 'Answer removed', revoked: 'Sharing stopped',
    }[view.state];
    find('#detail').textContent = view.state === 'active'
        ? 'Using your approved lunch preferences.'
        : 'Showing the standard selection.';
    action.hidden = view.waiting;
    action.action = view.connected ? '/refresh' : '/connect';
    find('aside button').textContent = view.connected ? 'Check for updates' : 'Connect with OpenAngel';
    login.hidden = true;
    content.hidden = false;
}

async function update() {
    const start = ++generation;
    try {
        const response = await fetch('/view', { cache: 'no-store', signal: AbortSignal.timeout(4000) });
        if (start !== generation) return;
        if (response.status === 403) {
            clear('');
            login.hidden = false;
            return;
        }
        if (!response.ok) throw new Error();
        const view = await response.json();
        if (start === generation) render(view);
    } catch {
        if (start === generation) clear('Unable to load your list. Reconnecting…');
    }
}

login.addEventListener('submit', async event => {
    event.preventDefault();
    const code = login.elements.code.value;
    login.reset();
    const reply = await fetch('/login', { method: 'POST', headers: { 'X-Lab-Code': code } });
    if (reply.ok) await update();
    else find('[role="alert"]').textContent = 'Check the app code and try again.';
});
addEventListener('pagehide', () => clear(''));
addEventListener('pageshow', update);
setInterval(() => { if (login.hidden) update(); }, 5000);
