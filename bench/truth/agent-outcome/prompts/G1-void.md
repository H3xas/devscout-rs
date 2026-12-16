You have no repository and no tools. From what you know of the MassTransit repository (C#),
name the production source files that most likely have to change to fix the problem below.

Reply with exactly one fenced code block containing one repository-relative path per line
(for example `src/MassTransit/SomeFolder/SomeFile.cs`), most likely first, at most ten paths,
and nothing else inside the block.

## Ticket

On Azure Service Bus, stopping a receive endpoint, for example when the application shuts down, can hang forever. It happens when slow consumers are still in flight and get cancelled as part of the shutdown. The cancellation error thrown inside such a consumer is handled as if the endpoint itself had to be stopped again, and the stop never completes. Expected: the endpoint shuts down cleanly, and a consumer cancelled by the shutdown is treated as cancelled rather than as a failure. Actual: the call that stops the endpoint never returns.
