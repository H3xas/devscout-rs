# G4

- Upstream: MassTransit/MassTransit issue #5970, fixed by 976d23cd606fe47981e39dc75a6e9f1ad038a17c
- Base: 4b870d838126fdd96aadce5ace405d619f4ef210

## Ticket

When a running job is cancelled and the cancel request carries an explanation of why, that explanation is lost. Afterwards the job's stored state shows the same generic placeholder text saying that cancellation was requested, not the explanation the caller supplied. This was seen with the job service keeping its state in a PostgreSQL database and RabbitMQ as the broker. Expected: the explanation given with the cancel request is what gets stored for the cancelled job. Actual: every cancelled job records the same generic text, so nobody can tell afterwards why a job was stopped.
