You are working in a checkout of the MassTransit repository (C#). There is no network, no web
access and no remote; you cannot build the code or run tests. Work only inside this directory.

A user reported the problem below. Find the cause in the source and fix it by editing the files
that need to change. Change production code, not tests. Do not commit, branch or stash: leave your
changes in the working tree. When you are done, reply with one short paragraph naming the files you
changed and why.

## Tools

You can read and edit files, list directories with `ls`, search file contents with the Grep
tool or with `rg` (ripgrep, e.g. `rg -n -w Symbol -g '*.cs'`), and find files by name with the
Glob tool.


## Ticket

When a running job is cancelled and the cancel request carries an explanation of why, that explanation is lost. Afterwards the job's stored state shows the same generic placeholder text saying that cancellation was requested, not the explanation the caller supplied. This was seen with the job service keeping its state in a PostgreSQL database and RabbitMQ as the broker. Expected: the explanation given with the cancel request is what gets stored for the cancelled job. Actual: every cancelled job records the same generic text, so nobody can tell afterwards why a job was stopped.
