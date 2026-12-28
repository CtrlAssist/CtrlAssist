# A token for the web interface's port

[The web interface](../architecture.md#the-web-interface) is served on a loopback port, which every user of the machine can reach, where the daemon's socket is in the user's runtime directory and is theirs alone.

The idea is that the web service takes a request only from a browser that holds a secret of the user's, so that another user of the same machine can't see or steer the first one's pads.

**What is there without it.** A request is taken only if it names the service's own address as its host and, where it says where it comes from, comes from a page of that address. That keeps out a script on any other page a browser has open, and a name another site gives the address. It doesn't keep out another user of the machine, who can ask from a browser or a program of their own and name the same host.

**Why deferred.** By the maintainer on 2026-12-28, asked which way it should work. A machine a person plays on with someone beside them has, as a rule, one user logged in; the web service is started by hand and no package ships it; and each way of getting a secret into a browser costs something where the page matters most, in Steam's overlay, where the address has to be one a person can type or keep as a bookmark and typing is done with a pad.

**The ways looked at.**

- **In the address once, then a cookie.** The service writes a random token to a file in the user's runtime directory. A command, or the tray, opens the page with the token in its address; the service sets a cookie for it and sends the browser on to the plain address, which is the one kept as a bookmark. A browser with no cookie gets a page that says how to get one. Nothing is typed, but something has to open the address in the browser that is to have it, and nothing of CtrlAssist's can open a page in Steam's overlay.
- **A code typed once.** The page asks for a short code that the command prints, as a television is paired. It works where nothing can open an address for the person, and costs typing with a pad once for each browser.
- **A socket in place of the port,** which a browser can't open, so this would want a helper in front of it and is no way by itself.

Either of the first two wants the bridge's WebSocket to carry the same proof as the page's files, a cookie being sent with both.

**Would bring it in.** A package that starts the web service by itself, since then it runs for people who never chose to; a report from a machine that several people are logged in to at once; or [the web interface on the network](web-interface-on-the-network.md), which needs to know a browser it has never seen and would settle this with it.

**What to learn first.** Whether Steam's overlay browser keeps a cookie from one session to the next, and whether anything can hand it an address: a session in the overlay answers both, and the first is [still unseen](../concerns/web-interface-untried.md).
