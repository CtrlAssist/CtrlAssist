// The page's own script, where no library keeps it: takes each page
// the service sends and changes only what differs, sends what is
// picked, and comes back by itself when the service does.

const page = document.getElementById('page');
const gone = document.getElementById('gone');
let live;

function connect() {
  live = new WebSocket(`ws://${location.host}/live/${page.dataset.page}`);
  live.onopen = () => { gone.hidden = true; };
  live.onmessage = (event) => {
    Idiomorph.morph(page, event.data, { morphStyle: 'innerHTML', ignoreActiveValue: true });
  };
  // The one wait in the page: there is no event for a service that
  // has come back but to try it.
  live.onclose = () => { gone.hidden = false; setTimeout(connect, 1000); };
}

function ask(element, more) {
  live.send(JSON.stringify({ ...element.dataset, ...more }));
}

page.addEventListener('click', (event) => {
  const button = event.target.closest('button[data-ask]');
  if (button) ask(button);
});
page.addEventListener('change', (event) => {
  const select = event.target.closest('select[data-ask]');
  if (select) ask(select, { value: select.value });
});
page.addEventListener('submit', (event) => {
  const form = event.target.closest('form[data-ask]');
  if (!form) return;
  event.preventDefault();
  ask(form, { to: form.elements.to.value });
});

connect();
feedPadsBySocket();
