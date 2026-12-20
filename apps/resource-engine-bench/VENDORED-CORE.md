# Vendored policy-core provenance

`vendor/resource-engine` is an exact, unmodified snapshot of `apps/resource-engine` from commit `397c18bbd0ebf69e781a47e74d7462b5688676e0` in `heylyfe/LyfeOS`, currently proposed by PR #29.

The independent `main`-based bench branch cannot use a sibling path dependency while #29 remains unmerged. Vendoring keeps recording, fixture tests, and replay builds offline and reproducible without changing #29 or `main`.

The snapshot was created with:

```sh
git archive 397c18bbd0ebf69e781a47e74d7462b5688676e0 apps/resource-engine | tar -x -C /tmp/resource-engine-core-397c18b
cp -a /tmp/resource-engine-core-397c18b/apps/resource-engine/. apps/resource-engine-bench/vendor/resource-engine/
diff -r /tmp/resource-engine-core-397c18b/apps/resource-engine apps/resource-engine-bench/vendor/resource-engine
```

`diff -r` reported no differences. Do not edit the vendored files independently. After #29 is available on the target base branch, replace this snapshot with the canonical sibling path dependency in a separately reviewed change and remove the duplicate.
