# transport-type-scope fixture

A small repository of invented vocabulary whose written transport type names
qualify in one C# type scope. Nothing here is built, and no package is
referenced.

`tests/transport_type_scope.rs` maps a copy and asserts the fact each case
states, or the fact it must not state. A twin holds the same call without the
nested type. Without the scope rule, the twin states the same fact as the case.

| Case | File(s) | What it covers |
| --- | --- | --- |
| project | `Fixture.csproj` | One SDK project gives the project model something to read. No implicit usings are on, so every file imports what it uses. |
| nested lookalike in the declaring type | `src/Nested/Depot.cs`, `src/Nested/DepotCall.cs` | The declaring class holds a nested type with the catalogue's simple name. A derived class in another file calls through the field, and the map records no fact. |
| twin: no nested lookalike | `src/Nested/PlainDepot.cs`, `src/Nested/PlainCall.cs` | The same call without the nested type records its fact. |
| inherited nested type, walked file | `src/Inherited/Root.cs`, `src/Inherited/Walked.cs` | A derived class declares the field and calls in the same file. The base's nested type makes the written name ambiguous, so no fact is recorded. |
| twin: walked file | `src/Inherited/WalkedTwin.cs` | The same shape without the base records its fact. |
| inherited nested type, inherited lookup | `src/Inherited/Host.cs`, `src/Inherited/HostCall.cs` | A derived class declares the field and a class derived from it calls in a third file. The base's nested type suppresses the fact. |
| twin: inherited lookup | `src/Inherited/HostTwin.cs`, `src/Inherited/HostCallTwin.cs` | The same shape without the base records its fact. |
| inherited nested type, enclosing type | `src/Inherited/Outer.cs` | A nested class declares the field and calls, and its enclosing type derives from the base that declares the nested type. No fact is recorded. |
| twin: enclosing type | `src/Inherited/OuterTwin.cs` | The same shape without the base records its fact. |
| base list keeps out the declaring type | `src/BaseList/Ledger.cs`, `src/BaseList/LedgerDerived.cs` | A class `LedgerDerived : Ledger` declares a nested type `Ledger`. The base list binds the namespace-level `Ledger`, so the call records its fact. |
| twin: base list | `src/BaseList/LedgerTwin.cs` | The same call records the same fact. |
| base list sees the enclosing type's inherited nested types | `src/BaseList/HolderBase.cs`, `src/BaseList/HolderHost.cs` | A nested class names `Holder` as its base. `Holder` is nested in the base of the enclosing type, and the call records its fact. |
| twin: inherited base name | `src/BaseList/HolderTwin.cs` | The same call records the same fact. |
| chain start on a nested lookalike | `src/Chain/ChainScope.cs` | A class declares a nested type with the catalogue's `IServiceCollection` name and passes one as a parameter. The chain gives no fact. |
| twin: chain start | `src/Chain/ChainTwin.cs` | The same chain on the catalogue type records its bus fact. |
| fact type through an inherited nested type | `src/Facts/MessageBase.cs`, `src/Facts/MessageHost.cs` | A message type written as the simple name of a nested type in the base resolves to that type's definition. |
| constant owner through an inherited nested type | `src/Facts/NamesBase.cs`, `src/Facts/NamesHost.cs` | The qualifier of a constant address names a nested static class of the base, and the fact holds the constant's value. |
| prior generation | `src/Nested/DepotCall.cs` | A seeded fragment of an earlier generation is not reused: the map records no fact for the lookalike case, as a cold run does. |
