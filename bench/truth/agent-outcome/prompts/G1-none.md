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

On Azure Service Bus, stopping a receive endpoint, for example when the application shuts down, can hang forever. It happens when slow consumers are still in flight and get cancelled as part of the shutdown. The cancellation error thrown inside such a consumer is handled as if the endpoint itself had to be stopped again, and the stop never completes. Expected: the endpoint shuts down cleanly, and a consumer cancelled by the shutdown is treated as cancelled rather than as a failure. Actual: the call that stops the endpoint never returns.
