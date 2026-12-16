# Recorded calls that differ

The 88 calls of the 0.11.0 agent round whose answer differs between 0.11.0 and 0.11.1. A call is right if it shows new uses
and each one is right in the source text. It is neutral if it shows no new use: a note, a mark, an order, a time or a count.

| Call | Command | Difference | Change | Verdict |
| --- | --- | --- | --- | --- |
| G1-verb-0 | `map .` | graph size and rebuild time | uses without a receiver | neutral |
| G1-verb-1 | `find BaseConsumeContext` | other order in `find` | uses without a receiver | neutral |
| G1-verb-2 | `refs BaseConsumeContext` | 28 new uses | uses without a receiver | right |
| G1-verb-3 | `refs BaseConsumeContext --all` | 31 new uses | uses without a receiver | right |
| G1-verb-4 | `read BaseConsumeContext` | 6 new uses | uses without a receiver | right |
| G1-verb-5 | `impact src/MassTransit/Contexts/Context/BaseConsumeContext.cs` | 18 lines of an affected file | uses without a receiver | right |
| G1-verb-6 | `impact src/MassTransit/Contexts/Context/BaseConsumeContext.cs --hops 2` | 18 lines of an affected file | uses without a receiver | right |
| G1-verb-7 | `tests BaseConsumeContext` | 1 coverage note | coverage in the answer | neutral |
| G1-index-1:56 | `read Agent` | 18 new uses, 18 rows past the limit | uses without a receiver | right |
| G1-index-1:74 | `tests Receiver.ExceptionHandler` | 1 coverage note | coverage in the answer | neutral |
| G1-index-1:94 | `find receive fault canceled operation cancelled consumer` | other order in `find` | uses without a receiver | neutral |
| G1-index-2:99 | `read MassTransit.Middleware.Agent` | 18 new uses, 18 rows past the limit | uses without a receiver | right |
| G1-index-3:42 | `refs NotifyFaulted` | 4 more candidates | uses without a receiver | right |
| G1-index-3:107 | `refs MassTransit.AzureServiceBusTransport.Receiver` | 22 new uses | uses without a receiver | right |
| G1-index-3:117 | `read MassTransit.Middleware.Agent` | 18 new uses, 18 rows past the limit | uses without a receiver | right |
| G1-index-4:3 | `find service bus retry policy` | other order in `find` | uses without a receiver | neutral |
| G1-index-4:8 | `find service bus retry policy` | other order in `find` | uses without a receiver | neutral |
| G1-index-4:74 | `find receive endpoint transport stop cancel consumer` | other order in `find` | uses without a receiver | neutral |
| G1-index-4:161 | `read MassTransit.Middleware.Agent` | 18 new uses, 18 rows past the limit | uses without a receiver | right |
| G1-index-4:168 | `read MassTransit.AzureServiceBusTransport.ServiceBusConnectionContext.CreateQueueProcessor` | 1 coverage note | coverage in the answer | neutral |
| G1-index-5:73 | `refs NotifyFaulted` | 4 more candidates | uses without a receiver | right |
| G1-index-5:227 | `refs ReceiveContextRescuePipeSpecification` | 2 new uses | uses without a receiver | right |
| G2-verb-0 | `map .` | graph size and rebuild time | uses without a receiver | neutral |
| G2-verb-2 | `refs PropertyCorrelationIdSelector` | 1 new use | uses without a receiver | right |
| G2-verb-3 | `refs PropertyCorrelationIdSelector --all` | 1 new use | uses without a receiver | right |
| G2-verb-7 | `tests PropertyCorrelationIdSelector` | 1 coverage note | coverage in the answer | neutral |
| G2-index-1:7 | `refs MessageCorrelationIdEventCorrelationBuilder` | 1 new use | uses without a receiver | right |
| G2-index-1:13 | `refs MessageCorrelationIdEventCorrelationBuilder` | 1 new use | uses without a receiver | right |
| G2-index-1:42 | `refs PropertyCorrelationIdSelector` | 1 new use | uses without a receiver | right |
| G2-index-1:128 | `find MessageTypeCache class` | 1 note on a changed index | note on a changed index | neutral |
| G2-index-1:130 | `find MessageTypeCache class` | 1 note on a changed index | note on a changed index | neutral |
| G2-index-2:6 | `refs PropertyCorrelationIdSelector` | 1 new use | uses without a receiver | right |
| G2-index-2:10 | `refs PropertyCorrelationIdSelector` | 1 new use | uses without a receiver | right |
| G2-index-2:17 | `refs MessageCorrelationIdEventCorrelationBuilder; refs CorrelatedByEventCorrelationBuilder` | 1 new use; 1 new use | uses without a receiver | right |
| G2-index-3:6 | `refs PropertyCorrelationIdSelector` | 1 new use | uses without a receiver | right |
| G2-index-3:17 | `refs MessageCorrelationIdEventCorrelationBuilder; refs CorrelationIdMessageSendTopologyConvention; refs TryGetMessageCorrelationId` | input from an earlier call that differs; 1 new use; 3 new uses; exit 0 to 1, a list in place of one answer | uses without a receiver | right |
| G2-index-3:62 | `read MassTransit.MessageTypeCache` | 8 new uses, 8 rows past the limit | uses without a receiver | right |
| G2-index-3:113 | `find MessageTypeCache` | 1 note on a changed index | note on a changed index | neutral |
| G2-index-3:115 | `find MessageTypeCache` | 1 note on a changed index | note on a changed index | neutral |
| G2-index-4:15 | `refs MassTransit.Configuration.MessageCorrelationIdEventCorrelationBuilder; refs MassTransit.Configuration.PropertyCorrelationIdSelector; re` | 1 new use; 1 new use; 1 new use | uses without a receiver | right |
| G2-index-4:69 | `read MassTransit.MessageTypeCache` | 8 new uses, 8 rows past the limit | uses without a receiver | right |
| G2-index-5:17 | `refs MessageCorrelationIdEventCorrelationBuilder` | 1 new use | uses without a receiver | right |
| G2-index-5:42 | `refs PropertyCorrelationIdSelector` | 1 new use | uses without a receiver | right |
| G3-verb-0 | `map .` | graph size and rebuild time | uses without a receiver | neutral |
| G3-verb-2 | `refs ConsumerAgent` | 26 new uses, 13 rows past the limit | uses without a receiver | right |
| G3-verb-3 | `refs ConsumerAgent --all` | 71 new uses | uses without a receiver | right |
| G3-verb-4 | `read ConsumerAgent` | 18 new uses, 5 rows past the limit | uses without a receiver | right |
| G3-verb-5 | `impact src/MassTransit/Transports/ConsumerAgent.cs` | 18 lines of an affected file | uses without a receiver | right |
| G3-verb-6 | `impact src/MassTransit/Transports/ConsumerAgent.cs --hops 2` | 18 lines of an affected file | uses without a receiver | right |
| G3-verb-7 | `tests ConsumerAgent` | 1 coverage note | coverage in the answer | neutral |
| G3-index-1:97 | `tests MassTransit.Transports.ConsumerAgent; find redelivered sqs transport` | 1 coverage note; other order in `find` | coverage in the answer, uses without a receiver | neutral |
| G3-index-1:118 | `refs IsTrackable --all; refs LogTransportDupe --all` | exit 1 to 0, 1 new use, one answer in place of a list; 1 coverage note | coverage in the answer, uses without a receiver | right |
| G3-index-2:55 | `refs IsTrackable` | input from an earlier call that differs; exit 1 to 0, 1 new use, one answer in place of a list | uses without a receiver | right |
| G3-index-2:56 | `refs LogTransportDupe` | 1 coverage note | coverage in the answer | neutral |
| G3-index-2:62 | `refs MassTransit.Transports.ConsumerAgent.Dispatch` | input from an earlier call that differs; exit 3 to 0, 7 new uses | uses without a receiver | right |
| G3-index-2:64 | `refs --all MassTransit.Transports.ConsumerAgent.Dispatch` | input from an earlier call that differs; exit 3 to 0, 7 new uses | uses without a receiver | right |
| G3-index-2:113 | `find sqs redeliver faulted message rethrow` | other order in `find` | uses without a receiver | neutral |
| G3-index-3:3 | `find duplicate delivery sqs` | other order in `find` | uses without a receiver | neutral |
| G3-index-3:15 | `refs LogTransportDupe` | 1 coverage note | coverage in the answer | neutral |
| G3-index-3:133 | `read LogTransportDupe` | 1 coverage note | coverage in the answer | neutral |
| G3-index-3:135 | `read LogTransportDupe` | 1 coverage note | coverage in the answer | neutral |
| G3-index-3:256 | `refs IReceivePipeDispatcher` | 4 lines with the mark of a changed file, 1 note on a changed index | callers in a changed file, note on a changed index | neutral |
| G3-index-4:24 | `find duplicate message receive warning` | other order in `find` | uses without a receiver | neutral |
| G3-index-4:63 | `tests MassTransit.AmazonSqsTransport.AmazonSqsReceiveLockContext` | 1 coverage note | coverage in the answer | neutral |
| G3-index-4:129 | `refs MassTransit.Transports.ConsumerAgent.IsTrackable` | exit 3 to 0, 1 new use | uses without a receiver | right |
| G3-index-4:131 | `refs MassTransit.Transports.ConsumerAgent.IsTrackable` | exit 3 to 0, 1 new use | uses without a receiver | right |
| G3-index-4:143 | `refs MassTransit.IAmazonSqsReceiveEndpointConfigurator.RedeliverVisibilityTimeout --all; find sqs redelivered visibility fault test; refs Ma` | 1 coverage note; other order in `find`; 12 new uses | coverage in the answer, uses without a receiver | right |
| G3-index-4:268 | `refs MassTransit.Transports.ConsumerAgent.Dispatch --all` | input from an earlier call that differs; exit 3 to 0, 7 new uses, 1 note on a changed index | uses without a receiver, note on a changed index | right |
| G3-index-4:275 | `find KafkaMessageConsumer IsTrackable Dispatch` | 1 note on a changed index | note on a changed index | neutral |
| G3-index-4:290 | `find ScopePipeContext` | 2 lines with the mark of a changed file, 1 note on a changed index | callers in a changed file, note on a changed index | neutral |
| G3-index-5:92 | `tests MassTransit.Transports.ConsumerAgent` | 1 coverage note | coverage in the answer | neutral |
| G3-index-5:129 | `refs IsTrackable --all; refs LogTransportDupe` | exit 1 to 0, 1 new use, one answer in place of a list; 1 coverage note | coverage in the answer, uses without a receiver | right |
| G4-verb-0 | `map .` | graph size and rebuild time | uses without a receiver | neutral |
| G4-verb-2 | `refs ConsumeJobContext` | 30 new uses, 16 rows past the limit | uses without a receiver | right |
| G4-verb-3 | `refs ConsumeJobContext --all` | 69 new uses | uses without a receiver | right |
| G4-verb-5 | `impact src/MassTransit/JobService/JobService/ConsumeJobContext.cs` | other order in `impact` | uses without a receiver | neutral |
| G4-verb-6 | `impact src/MassTransit/JobService/JobService/ConsumeJobContext.cs --hops 2` | other order in `impact` | uses without a receiver | neutral |
| G4-verb-7 | `tests ConsumeJobContext` | 1 coverage note | coverage in the answer | neutral |
| G4-index-1:21 | `refs PublishJobCanceled; refs CancelCurrentJobAttempt; refs SendCancelJobAttempt` | 1 coverage note; 1 coverage note; 1 coverage note | coverage in the answer | neutral |
| G4-index-1:75 | `read MassTransit.JobStateMachineBehaviorExtensions; refs MassTransit.JobStateMachineBehaviorExtensions --all` | 54 lines with the mark of a changed file, 1 note on a changed index; 2 new uses, 68 lines with the mark of a changed file, 1 note on a changed index | uses without a receiver, callers in a changed file, note on a changed index | right |
| G4-index-1:77 | `refs MassTransit.JobStateMachineBehaviorExtensions --all` | 2 new uses, 68 lines with the mark of a changed file, 1 note on a changed index | uses without a receiver, callers in a changed file, note on a changed index | right |
| G4-index-2:49 | `refs MassTransit.JobService.JobHandle.Cancel --all` | 1 coverage note | coverage in the answer | neutral |
| G4-index-2:76 | `refs MassTransit.JobStateMachineBehaviorExtensions.PublishJobCanceled --all` | 1 coverage note | coverage in the answer | neutral |
| G4-index-2:107 | `find ThenExtensions Then` | 1 note on a changed index | note on a changed index | neutral |
| G4-index-3:40 | `refs JobHandle.Cancel` | 1 coverage note | coverage in the answer | neutral |
| G4-index-3:51 | `refs PublishJobCanceled --all` | 1 coverage note | coverage in the answer | neutral |
| G4-index-4:60 | `refs PublishJobCanceled --all` | 1 coverage note | coverage in the answer | neutral |
| G4-index-5:16 | `refs PublishJobCanceled` | 1 coverage note | coverage in the answer | neutral |
