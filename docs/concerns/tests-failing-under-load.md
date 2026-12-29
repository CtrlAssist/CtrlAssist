# Three tests failed once each under load, and not again

Three tests failed once each on 2026-12-28, in runs of all the tests on the maintainer's desktop, and passed every time after, alone and with all the tests. None was quarantined: the rule (see [testing.md](../testing.md)) is that a flaky test is ignored as flaky, never retried, and once is not yet enough to call one flaky.

**What was seen,** on Linux 7.3.9, 32 cores, the tests run in parallel as nextest runs them by default:

- **`ctrlassist::it steam::a_steam_controller_beside_a_dualsense_and_swapped_in_and_out`,** on the branch of Moonshine streams (#120), run on the host, its fake pads made through uhid: it took 9 seconds where it takes about 1.6, and the Steam Controller's last published state had it disconnected (`left: Some((false, None))`, the test's barrier wanting it connected). It failed in 1 of 24 runs of all the tests on that branch, and in none of 10 on `main` run alternately with them, nor in 3 runs of it alone. No stream is in it, and the branch's changes to the daemon are in no path it takes that `main`'s isn't. The guess, unchecked: the pad's node goes and comes as the setup stops and its raw node is let go, and under load the daemon publishes the going before the coming.
- **`ctrlassist::it bridge::a_client_through_the_bridge_follows_the_daemon_as_one_on_the_socket_does`,** from the WebUI's bridge, in a sandbox with no pads: once in a run of all the tests on the branch of a stream's sound (#206), and passed on 3 runs of it alone and on every run of all the tests since.
- **`ctrlassist-runtime bus::tests::on_the_users_own_socket_a_name_is_taken_and_asked_for_on_their_bus`,** in a sandbox with no pads: once in a run of all the tests on #206 just after `main` was merged in, and passed on 3 runs of it alone.

The two branches it was seen on change none of the second's or third's code.

**What wasn't:** the daemon's log for the first, and what else the machine was doing; a stream was being played on it during some of the runs, and Chrome had once before taken the tests' raw nodes ([browser-keeps-raw-nodes.md](browser-keeps-raw-nodes.md)), though not then.

**Risk.** Low for a person: these are tests. For whoever runs the tests, a failure that names no cause, and a red CI run now and then if CI's runner meets the same.

**Mitigation.** None yet. A run that fails one of these again is to be kept whole, its output and the daemon's log where there is one.

**Closes when** each has been run a few hundred times under the same load with its logs kept, and either fails again and is fixed or quarantined as flaky with what was found, or doesn't and this is struck.
