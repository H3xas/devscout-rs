# Static transport namespace fixtures

These invented, package-free projects record evaluation-only evidence from .NET SDK 8.0.121.
The local global.json disables roll-forward. Each named directory is a separate repository root;
its app/Fixture.csproj is the project. Oracle runs copy the tree to a temporary directory with
isolated HOME, dotnet home and package locations so ancestor files cannot affect evaluation.

The oracle runs `dotnet msbuild Fixture.csproj -getProperty:ImplicitUsings -getItem:Using`
without a target or restore. oracle.json retains the raw property, ordered plain item identities
and sorted unique namespace evidence, or an evaluation error. A refused row records the oracle
result without claiming that its unsupported semantics are implemented. No SDK metadata or
absolute paths are committed. Ordinary Rust tests replay these values without build tools.

Run the live comparison with the pinned SDK on PATH:

```sh
cargo test --test transport_usings_oracle -- --ignored --nocapture
```

TRANSPORT_ORACLE_DOTNET can name the dotnet executable in a dedicated pinned installation.
The live test fails when that SDK is missing or output differs.

The matrix covers the core, Web and Worker SDKs; absent, empty and disabled properties;
props-only enable, project override, comments, XML entities and ordinal Unicode comparisons; late item properties and
group-entry guards and unrelated item metadata; props/project/targets item order, duplicate
Include and case-insensitive
Remove; nearest-file masking, literal/backslash and current-file imports; both upward-search
functions and the default start; nested props importing root props; repeated imports; project
versus importing-file Exists context; false optional imports; alias/static exclusion; unknown
Include, Remove, override and import guards; irrelevant unknown settings; missing imports,
cycles and malformed XML. A newer target-framework spelling retains the pinned namespace
model without claiming build support.

Mapping uses a static model and never executes these projects. Unsupported relevant declarations,
unknown dependencies, unsafe paths and exceeded bounds supply no evaluated namespace evidence.
Source imports remain independent. The ordinary test suite also covers shared-unit isolation,
read-once input certification and source-scope-independent freshness transitions.
