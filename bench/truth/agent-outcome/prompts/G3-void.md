You have no repository and no tools. From what you know of the MassTransit repository (C#),
name the production source files that most likely have to change to fix the problem below.

Reply with exactly one fenced code block containing one repository-relative path per line
(for example `src/MassTransit/SomeFolder/SomeFile.cs`), most likely first, at most ten paths,
and nothing else inside the block.

## Ticket

On the Amazon SQS transport, a receive endpoint is configured so that a message whose consumer faults is handed back to the queue for redelivery instead of being retried in process. The consumer throws on every attempt. Expected: after each failure the queue makes the message visible again, and the consumer receives it several more times with the redelivered flag set. Actual: after the first failure the log shows a warning about a duplicate delivery, and the message is never made visible again; it is not delivered to the consumer a second time.
