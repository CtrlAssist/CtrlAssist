# What is offered to Moonshine

Drafts of the two issues for [hgaiser/moonshine](https://github.com/hgaiser/moonshine), for [the plan](../moonshine.md)'s last step. The maintainer of CtrlAssist posts them; nothing here has been posted. Each is an issue first, with a branch of [the fork](https://github.com/CtrlAssist/moonshine) to read, and a pull request only if Moonshine's maintainer wants one.

| Draft | Branch of the fork | On |
|---|---|---|
| [`isolation.md`](isolation.md) | [`isolation`](https://github.com/CtrlAssist/moonshine/tree/isolation), three commits | Moonshine's `main` at `f803a21` |
| [`remapper.md`](remapper.md) | [`remapper-2`](https://github.com/CtrlAssist/moonshine/tree/remapper-2), one commit | `isolation` |

The first stands without CtrlAssist and is posted first. The second is posted once the first has an answer, since it is built on it and its shape depends on what becomes of the first.

`remapper-2` has the same tree as the fork's `remapper`, the branch the work was done and reviewed on, with its seven commits made four. `remapper` stays as it is.

Before posting either: both checks named in it have passed against the branches as they stand, the branches are rebased if Moonshine's `main` has moved, and the links to this repository's checks point at `main` once the work is merged here.

Moonshine as released has no helper run by a udev rule, so the hole a review found in an earlier form of the fork's rule (a device's `phys` on a helper's command line) was never Moonshine's, and there is nothing to report in private.
