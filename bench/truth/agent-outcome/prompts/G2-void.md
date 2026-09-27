You have no repository and no tools. From what you know of the MassTransit repository (C#),
name the production source files that most likely have to change to fix the problem below.

Reply with exactly one fenced code block containing one repository-relative path per line
(for example `src/MassTransit/SomeFolder/SomeFile.cs`), most likely first, at most ten paths,
and nothing else inside the block.

## Ticket

A saga state machine correlates its events automatically when the event message has a unique identifier property with the conventional name. That works when the property is declared directly on the event's interface. If the same property is moved up to a base interface that the event interface extends, the state machine can no longer correlate those events and fails to configure them. Expected: an identifier property inherited from a base interface or a base class is found just like one declared directly on the message type. Actual: inherited identifier properties are ignored, and correlation only works when the message also implements the explicit correlation marker interface.
