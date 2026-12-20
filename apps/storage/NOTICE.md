# NOTICE

This Storage app is part of LyfeOS.

## RustyFiles

Portions of the storage-engine design and structure are adapted from
**RustyFiles** (https://github.com/gelenmedya/rustyfiles), commit
`66d88495fb91f9cfc43c6d7340dba04a7966a122`, licensed under the MIT License.
The MIT license text is reproduced in `LICENSE-RUSTYFILES`.

Adapted concepts: the struct-of-arrays directory tree with `u32` ids and a
UTF-16 name pool, the bounded streaming `$MFT` read/parse pipeline, the
unprivileged USN journal approach, the squarified treemap layout, and the
separation of a privileged helper from the UI.

No RustyFiles source file was copied verbatim in this phase; the implementation
in `src/` is an independent Rust implementation with additional correctness
work (allocated size, physical hard-link accounting, WOF allocation
correction, explicit resident-file semantics, cache and API).

## Treemap algorithm

The layout implements the published squarified treemap algorithm of
Mark Bruls, Kees Huizing and Jarke J. van Wijk, "Squarified Treemaps" (2000).

## WizTree

No WizTree code, data or binaries are included. WizTree is proprietary and was
used only as a black-box benchmark subject under its EULA.
