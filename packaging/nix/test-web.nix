# The web interface as installed by the NixOS module with its unit
# turned on and its port named, for a user with no graphical session: the service finds the
# page the package installed, serves it and the module a browser runs,
# answers what a page asks it, takes the bridge's WebSocket, refuses
# another site, and is listed among the daemon's clients. No browser
# runs here: that the page runs in one is seen by hand.
{
  pkgs,
  package,
  module,
}:
pkgs.testers.runNixOSTest {
  name = "ctrlassist-web";

  nodes.machine = {
    imports = [ module ];
    services.ctrlassist = {
      enable = true;
      inherit package;
      webui = true;
      # Not the usual one, so that the option is seen to reach the unit.
      port = 7900;
    };
    users.users.alice = {
      isNormalUser = true;
      uid = 1000;
      password = "alice";
      # Her services run with nobody logged in.
      linger = true;
    };
    environment.systemPackages = [ pkgs.curl ];
  };

  testScript = ''
    def as_alice(command):
        return machine.succeed(f"su -l alice -c 'XDG_RUNTIME_DIR=/run/user/1000 {command}'")

    def get(path, *headers):
        given = " ".join(f"-H \"{header}\"" for header in headers)
        return machine.succeed(f"curl --silent --include --max-time 20 {given} http://127.0.0.1:7900{path}")

    machine.wait_for_unit("multi-user.target")
    machine.wait_for_unit("ctrlassist-web.service", "alice")
    machine.wait_for_open_port(7900, "127.0.0.1")
    machine.fail("curl --silent --max-time 2 http://127.0.0.1:7878/")

    with subtest("the installed page is found and served"):
        page = get("/")
        assert "200 OK" in page and "ctrlassist_web_page.js" in page, page
        module = machine.succeed("curl --silent --head http://127.0.0.1:7900/ctrlassist_web_page_bg.wasm")
        assert "200 OK" in module and "application/wasm" in module, module
        assert "200 OK" in get("/ctrlassist_web_page.js")
        assert "200 OK" in machine.succeed("curl --silent --head http://127.0.0.1:7900/THIRD-PARTY-LICENSES.html")

    with subtest("what a page can't know in a browser is answered"):
        version = as_alice("ctrlassist --version").split()[1]
        assert get("/version").strip().endswith(version)
        assert '"client": "web"' in get("/diagnostics")

    with subtest("the bridge takes a page's socket, and another site is refused"):
        upgrade = (
            "Connection: Upgrade",
            "Upgrade: websocket",
            "Sec-WebSocket-Version: 13",
            "Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==",
        )
        taken = machine.succeed(
            "curl --silent --include --max-time 2 --http1.1 "
            + " ".join(f"-H \"{header}\"" for header in upgrade)
            + " http://127.0.0.1:7900/bridge || true"
        )
        assert "101 Switching Protocols" in taken, taken
        assert "403 Forbidden" in get("/", "Origin: http://evil.example")
        assert "403 Forbidden" in get("/", "Host: evil.example")

    with subtest("the service is listed among the daemon's clients"):
        machine.wait_until_succeeds(
            "su -l alice -c 'XDG_RUNTIME_DIR=/run/user/1000 ctrlassist status' | grep -q 'clients: web'"
        )

    with subtest("stopped as systemd stops it, it ends cleanly"):
        as_alice("systemctl --user stop ctrlassist-web.service")
        assert "Result=success" in as_alice("systemctl --user show -p Result ctrlassist-web.service")
  '';
}
