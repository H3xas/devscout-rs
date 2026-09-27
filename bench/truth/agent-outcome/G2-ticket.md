# G2

- Upstream: MassTransit/MassTransit issue #4697, fixed by 349c5e1ecde8e25cbbbeaaac0635fc5a92f9218a
- Base: 2f7eaa6f2582397d80fd38d77aceb5cf3a633378

## Ticket

A saga state machine correlates its events automatically when the event message has a unique identifier property with the conventional name. That works when the property is declared directly on the event's interface. If the same property is moved up to a base interface that the event interface extends, the state machine can no longer correlate those events and fails to configure them. Expected: an identifier property inherited from a base interface or a base class is found just like one declared directly on the message type. Actual: inherited identifier properties are ignored, and correlation only works when the message also implements the explicit correlation marker interface.
