# Transport prefilter

Each file declares one message type and names no prefilter word beyond its attribute.
The two unqualified forms import the catalogue namespace; the qualified form needs no import.

| File | Attribute | Entity name | Message type |
| --- | --- | --- | --- |
| `Short.cs` | Short name | `parcel-short` | `Parcels.ShortParcel` |
| `Long.cs` | Full name | `parcel-long` | `Parcels.LongParcel` |
| `Qualified.cs` | Namespace-qualified short name | `parcel-qualified` | `Parcels.QualifiedParcel` |
