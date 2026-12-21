# What is offered to Moonshine

Drafts of the two issues for [hgaiser/moonshine](https://github.com/hgaiser/moonshine), for [the plan](../moonshine.md)'s last step. The maintainer of CtrlAssist posts them; nothing here has been posted. Each is an issue first, with a branch of [the fork](https://github.com/CtrlAssist/moonshine) to read, and a pull request only if Moonshine's maintainer wants one.

| Draft | Branch of the fork | On |
|---|---|---|
| [`isolation.md`](isolation.md) | [`post/isolation`](https://github.com/CtrlAssist/moonshine/tree/post/isolation), three commits | Moonshine's `main` at `f803a21` |
| [`remapper.md`](remapper.md) | [`post/remapper`](https://github.com/CtrlAssist/moonshine/tree/post/remapper), one commit | `post/isolation` |

The first stands without CtrlAssist. The second is built on it, and is posted right after it, so that the direction is seen whole: its `#NNN` is the first's number.
`post/isolation` and `post/remapper` are the branches to post from: the same trees as `isolation` (`d1ed793`) and `remapper-2` (`acd85ca`), the branches the work was done and reviewed on, with each fix folded into the commit it belongs to. Those two stay as they are, and `remapper-2` has the lines of JSON in its history, at `2d3df30`.
`remapper-2` has the same tree as the fork's `remapper`, the branch the work was done and reviewed on, with its seven commits made four. `remapper` stays as it is.

Before posting either: both checks named in it have passed against the branches as they stand, the branches are rebased if Moonshine's `main` has moved, and the links to this repository's checks point at `main` once the work is merged here.

Moonshine as released has no helper run by a udev rule, so the hole a review found in an earlier form of the fork's rule (a device's `phys` on a helper's command line) was never Moonshine's, and there is nothing to report in private.
