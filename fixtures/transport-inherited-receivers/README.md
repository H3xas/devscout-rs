# transport-inherited-receivers fixture

A small repository of invented vocabulary whose catalogue calls read a
receiver that the walked file does not declare. The declaration is in another
part of the same partial type, in a repository base class, or in those places
for an enclosing type. Nothing here is built, and no package is referenced.

`tests/transport_inherited_receivers.rs` maps a copy and compares each case
with a twin call whose receiver its own file declares. The twin is the same
call with the same value, so the two facts must agree on every key but `file`
and `line`.

| Case | File(s) | What it covers |
| --- | --- | --- |
| project | `Fixture.csproj` | One SDK project gives the project model something to read. No implicit usings are on, so every file imports what it uses. |
| message type | `src/Alpha/Orders.cs` | The message type a topology call names, so both the case and its twin resolve the same definition. |
| partial, bare name | `src/Alpha/Relay.Part.cs`, `src/Alpha/Relay.Bare.cs`, `src/Twins/RelayTwins.cs` | A field declared in another part types a bare-name receiver. The call's file holds no catalogue type name, only `GetSendEndpoint`. |
| partial, `this.` | `src/Alpha/Relay.Part.cs`, `src/Alpha/Relay.Property.cs`, `src/Twins/RelayTwins.cs` | A property of another part types a `this.`-qualified receiver. |
| partial, nested type | `src/Alpha/Relay.Part.cs`, `src/Alpha/Relay.Nested.cs`, `src/Twins/RelayTwins.cs` | A nested type reads a member of another part of its enclosing partial type. |
| partial, lambda argument | `src/Alpha/Relay.Part.cs`, `src/Alpha/Relay.Lambda.cs`, `src/Twins/RelayTwins.cs` | A call on an inherited configurator types its lambda argument, and the nested call records its fact. |
| base class, bare and `base.` | `src/Beta/VesselBase.cs`, `src/Beta/Vessel.cs`, `src/Beta/VesselTwins.cs` | A field of a direct base class types both a bare name and `base.name`. |
| base of a base | `src/Beta/VesselBase.cs`, `src/Beta/Vessel.cs`, `src/Beta/VesselTwins.cs` | A property declared two classes up types a bare name. |
| generic base | `src/Beta/Carrier.cs`, `src/Beta/VesselTwins.cs` | A field of `Carrier<TMessage>` whose own type is not a type parameter types a bare name. |
| declaring file imports the package | `src/Beta/Docked.cs`, `src/Beta/VesselTwins.cs` | The declaring file imports the catalogue namespace while the walked file does not. |
| refusal: base outside the repository | `src/Refusals/Outside.cs` | The base type is not in the repository, so the name is never typed. |
| refusal: repository lookalike | `src/Refusals/Fakes.cs`, `src/Refusals/LookalikeBase.cs`, `src/Refusals/Lookalike.cs` | The member type qualifies to a repository type with a catalogue type's simple name, also though the walked file imports the catalogue namespace. |
| refusal: type parameter | `src/Refusals/DepotCarrier.cs`, `src/Refusals/Lockers.cs` | The member type is a type parameter of the declaring type. |
| refusal: a name the file binds | `src/Refusals/Shadows.cs` | A pattern variable, an `out` variable, a `catch` variable, a query range variable and a deconstruction name each hide a same-named base member. |
| refusal: no recorded type | `src/Refusals/Stopped.cs` | The first base that declares the name declares it as `string`, and the lookup stops there. |
| refusal: wrong catalogue type | `src/Refusals/WrongKind.cs` | The member type is a catalogue type that does not derive from the receiver type of the call's overload. |
| refusal: two class bases | `src/Refusals/Split.cs` | Two parts of one type name two different class bases that each declare the name. |
| refusal: interface member | `src/Refusals/InterfaceOnly.cs` | Only an interface the type implements declares the name. |
| refusal: base cycle | `src/Refusals/Cycle.cs` | The bases form a cycle. The map ends and records no fact. |
| outside the envelope: configurator member alone | `src/Refusals/ConfiguratorPart.cs`, `src/Refusals/ConfiguratorOnly.cs` | A file whose only catalogue text is a configurator member on an inherited configurator holds no prefilter word, so the walk never admits it. |
| prior generation | `src/Alpha/Relay.Bare.cs` | A seeded fragment of an earlier generation is not reused: the map records the first case's fact as a cold run does. |
