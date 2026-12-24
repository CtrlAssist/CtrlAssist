# The diagnostic bundle's keys in reading order

The [diagnostic bundle](../diagnostics.md) is printed with its keys in alphabetical order at every level, because it is rendered through `serde_json`'s loose values, which sort them. So `schema_version` and `made_by`, which say what the rest is, come after `profiles`, and a node's `acl` comes before its `pad`.

The idea is for the bundle to read in the order its doc shows: `schema_version`, `made_by`, `daemon_problem`, `parts`, `daemon`, `hosts`, `pads`, `setups`, `profiles`, and within a node `pad`, `driver`, `node`, `mode`, `owner`, `group`, `acl`, `readable`, `writable`. Two ways were weighed:

- **Typed structs for the bundle.** Rendered from structs that derive `Serialize`, its keys come out as declared, and nothing else changes. About sixty lines of the renderer's top level.
- **`serde_json`'s `preserve_order`,** one feature and the `indexmap` dependency. Features unify across the workspace, so `ctrlassist status --json`, the only other JSON built from loose values outside tests, would change from alphabetical to the order its code writes. What is on the wire and on disk is typed, and unaffected either way.

**Why deferred.** A script doesn't read by order, and a person can search for a key. The maintainer chose to leave it on 2026-12-24, when the bundle's second schema was built.

**Would bring it in.** Bundles in bug reports proving hard to read by eye; or the next change of the bundle's schema, which would touch the renderer anyway.
