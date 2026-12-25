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

On the Amazon SQS transport, a receive endpoint is configured so that a message whose consumer faults is handed back to the queue for redelivery instead of being retried in process. The consumer throws on every attempt. Expected: after each failure the queue makes the message visible again, and the consumer receives it several more times with the redelivered flag set. Actual: after the first failure the log shows a warning about a duplicate delivery, and the message is never made visible again; it is not delivered to the consumer a second time.
