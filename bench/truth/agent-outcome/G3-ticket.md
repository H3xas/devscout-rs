# G3

- Upstream: MassTransit/MassTransit issue #5159, fixed by 0dd16fc59a7887acd52ff9752a6a029e38b3869d
- Base: 191607f2ef218e763d5d06b24d8624e7b8433b8f

## Ticket

On the Amazon SQS transport, a receive endpoint is configured so that a message whose consumer faults is handed back to the queue for redelivery instead of being retried in process. The consumer throws on every attempt. Expected: after each failure the queue makes the message visible again, and the consumer receives it several more times with the redelivered flag set. Actual: after the first failure the log shows a warning about a duplicate delivery, and the message is never made visible again; it is not delivered to the consumer a second time.
