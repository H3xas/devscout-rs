You are working in a checkout of the MassTransit repository (C#). There is no network, no web
access and no remote; you cannot build the code or run tests. Work only inside this directory.

A user reported the problem below. Find the cause in the source and fix it by editing the files
that need to change. Change production code, not tests. Do not commit, branch or stash: leave your
changes in the working tree. When you are done, reply with one short paragraph naming the files you
changed and why.

## Tools

You can read and edit files, list directories with `ls`, and run `devscout`, a code index of
this repository that is already built. It answers name-level and reachability questions from a
prebuilt graph:

- `devscout find <words>`: files and declarations whose name or purpose matches the words.
- `devscout refs <Symbol>`: every reference to a type or member, grouped by edge kind, with file
  and line (`--all` also prints lower-confidence edges).
- `devscout read <Symbol>`: the declaration's span plus its inbound references.
- `devscout impact <file|Symbol> [--hops N]`: what else must be looked at if it changes.
- `devscout tests <Symbol>`: tests that reach a symbol.

There is no text search tool; use `devscout` to find code and read files to inspect it.


## Ticket

When a running job is cancelled and the cancel request carries an explanation of why, that explanation is lost. Afterwards the job's stored state shows the same generic placeholder text saying that cancellation was requested, not the explanation the caller supplied. This was seen with the job service keeping its state in a PostgreSQL database and RabbitMQ as the broker. Expected: the explanation given with the cancel request is what gets stored for the cancelled job. Actual: every cancelled job records the same generic text, so nobody can tell afterwards why a job was stopped.
