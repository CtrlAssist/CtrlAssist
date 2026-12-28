# The web interface on the network

[The web interface](../architecture.md#the-web-interface) listens on loopback alone, for a browser on the same machine.

The idea is a setting that has it listen on the network too, so the person helping could drive it from a phone or a laptop in the same room, with no terminal and nothing installed.

**Why deferred.** The maintainer chose loopback for the first design on 2026-12-25. On a network the service has to know a browser it has never seen: a pairing of some kind, and either plain HTTP that anyone on the network can read and change, or a certificate that no browser trusts by itself.

**Would bring it in.** The web interface built and in use, and somebody asking for it.

**What it would look at again.** The live channel: on a network a WebSocket holds a pad's live view back behind a lost packet, which WebTransport's datagrams don't, and its certificate would be one the pairing already has to settle. And whether a slow link makes a round trip for every pick too slow, which is what running the page's logic in the browser would answer.
