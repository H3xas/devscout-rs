# Publish call-shapes fixture

The harbour bus, the crate messages and the worker registration use invented names.
`Installation` registers a handler for each message. `ControlSites` holds one
member-access publish site per message.

| File | Expected publish sites |
| --- | --- |
| `BareCalls.cs` | Bare calls of inherited helpers. `Publish` is a seed verb and `Emit` is a rooted non-seed verb. Each verb has a generic type-argument site, a constructed-argument site and a plain identifier-argument site. All six sites reach their handler. |
| `ConditionalCalls.cs` | The same six sites, written as `_bus?.M(…)`. All six sites reach their handler through the receiver's conditional member binding. |
| `ControlSites.cs` | One member-access site for each message. This is the control that fixes the message's evidence word. |
| `Wrapper.cs` | `Forward` gives its own type parameter to a bare seed-verb call. A member-access call and a bare call of it each reach the handler. |
| `RefusedGuarded.cs` | Guarded names, with and without `Try`, emit no hop in any message shape, bare or conditional. |
| `RefusedHandleBind.cs` | Names whose first word is `Handle` or `Bind`, with and without `Try`, emit no hop in any message shape, bare or conditional. |
| `RefusedRootless.cs` | Names that hold a root inside a longer word, and names with no root, emit no hop in any message shape, bare or conditional. |
| `RefusedRelay.cs` | `Relay` gives its caller's message to a rooted non-seed verb, so neither a call of it nor its own body is promoted. |
