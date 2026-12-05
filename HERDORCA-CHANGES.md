# Herdorca change notices

Herdorca is an independently maintained fork of Herdr Desktop. The initial fork is based on `5878172fc3ce423b9a24140d667a6c0a86eb33f5`.

Herdorca adds Orca tab discovery and attachment, worktree import, restoration of Orca-backed panes, automatic startup of the matching local Orca runtime, and an embedded macOS review view for orca-diff. The package and launcher bundle the Orca adapter, Node, and herdr-core. The Orca runtime and herdr-core source are unmodified.

Herdr Desktop's [Apache 2.0 license](LICENSE) and [third-party notices](THIRD-PARTY-NOTICES) accompany the fork. The Orca adapter imports Orca modules at build time under the [Orca MIT license](tools/orca-bridge/ORCA-LICENSE). The initial Orca baseline is `8e15406b356722fb84a6343c840f23292b945a48`. The orca-diff web application is maintained separately.
