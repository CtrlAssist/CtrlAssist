// All the script of ours on the page htmx keeps: the line that says
// the service is gone, shown and hidden as htmx says its socket closed
// and opened; and the pads' cards.
const gone = document.getElementById('gone');
document.addEventListener('htmx:ws:close', () => { gone.hidden = false; });
document.addEventListener('htmx:ws:after:connection', () => { gone.hidden = true; });
feedPadsBySocket();
