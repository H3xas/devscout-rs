You have no repository and no tools. From what you know of the MassTransit repository (C#),
name the production source files that most likely have to change to fix the problem below.

Reply with exactly one fenced code block containing one repository-relative path per line
(for example `src/MassTransit/SomeFolder/SomeFile.cs`), most likely first, at most ten paths,
and nothing else inside the block.

## Ticket

When a running job is cancelled and the cancel request carries an explanation of why, that explanation is lost. Afterwards the job's stored state shows the same generic placeholder text saying that cancellation was requested, not the explanation the caller supplied. This was seen with the job service keeping its state in a PostgreSQL database and RabbitMQ as the broker. Expected: the explanation given with the cancel request is what gets stored for the cancelled job. Actual: every cancelled job records the same generic text, so nobody can tell afterwards why a job was stopped.
