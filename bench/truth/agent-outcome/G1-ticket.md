# G1

- Upstream: MassTransit/MassTransit issue #4026, fixed by e5b42c22962d4c91a34ed9f060a3dbc58ad11b91
- Base: 1e60cf700e94c88fe21daf7607b3a1953807ee9c

## Ticket

On Azure Service Bus, stopping a receive endpoint, for example when the application shuts down, can hang forever. It happens when slow consumers are still in flight and get cancelled as part of the shutdown. The cancellation error thrown inside such a consumer is handled as if the endpoint itself had to be stopped again, and the stop never completes. Expected: the endpoint shuts down cleanly, and a consumer cancelled by the shutdown is treated as cancelled rather than as a failure. Actual: the call that stops the endpoint never returns.
