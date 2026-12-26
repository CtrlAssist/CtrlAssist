// A pad's live card: its sticks, triggers and buttons as plain shapes,
// drawn from the pad's state many times a second. No page library
// draws this; whichever keeps the rest of the page, this sits beside.

const BUTTONS = {
  south: [250, 120], east: [270, 100], north: [250, 80], west: [230, 100],
  'left-bumper': [70, 30], 'right-bumper': [250, 30],
  select: [140, 70], start: [180, 70], mode: [160, 55],
  'left-thumb': [110, 130], 'right-thumb': [210, 130],
  'dpad-up': [70, 85], 'dpad-down': [70, 115], 'dpad-left': [55, 100], 'dpad-right': [85, 100],
};

function drawPad(canvas, state) {
  if (!canvas || !state || !state.left) return;
  const g = canvas.getContext('2d');
  const held = new Set(state.buttons || []);
  g.clearRect(0, 0, canvas.width, canvas.height);
  g.lineWidth = 2;
  // Triggers: a bar each, filled as far as it is pulled.
  [[40, 0], [220, 1]].forEach(([x, i]) => {
    g.strokeStyle = '#888'; g.strokeRect(x, 8, 60, 8);
    g.fillStyle = '#a78bfa'; g.fillRect(x, 8, 60 * state.triggers[i], 8);
  });
  // Sticks: a ring each, and a dot where the stick is.
  [[110, 130, state.left], [210, 130, state.right]].forEach(([x, y, at]) => {
    g.strokeStyle = '#888'; g.beginPath(); g.arc(x, y, 24, 0, 7); g.stroke();
    g.fillStyle = '#a78bfa'; g.beginPath(); g.arc(x + at[0] * 20, y + at[1] * 20, 7, 0, 7); g.fill();
  });
  for (const [name, [x, y]] of Object.entries(BUTTONS)) {
    if (name.endsWith('thumb')) {
      if (held.has(name)) { g.strokeStyle = '#4ade80'; g.beginPath(); g.arc(x, y, 28, 0, 7); g.stroke(); }
      continue;
    }
    g.beginPath(); g.arc(x, y, 8, 0, 7);
    if (held.has(name)) { g.fillStyle = '#4ade80'; g.fill(); } else { g.strokeStyle = '#888'; g.stroke(); }
  }
}

// For a page whose library has no channel for this: a WebSocket per
// card, opened when the card comes into the page and closed when it
// goes, however it came or went.
function feedPadsBySocket() {
  const open = new Map();
  const look = () => {
    for (const canvas of document.querySelectorAll('canvas.pad[data-pad]')) {
      if (open.has(canvas)) continue;
      const socket = new WebSocket(`ws://${location.host}/pad/${canvas.dataset.pad}`);
      socket.onmessage = (event) => drawPad(canvas, JSON.parse(event.data));
      open.set(canvas, socket);
    }
    for (const [canvas, socket] of open) {
      if (!canvas.isConnected) { socket.close(); open.delete(canvas); }
    }
  };
  new MutationObserver(look).observe(document.body, { childList: true, subtree: true });
  look();
}
