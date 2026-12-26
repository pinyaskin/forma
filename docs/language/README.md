# Forma language reference

A document describes data and behavior. A project combines documents into named packages. The compiler resolves references and checks the model without executing service calls.

| Topic | Constructs |
| --- | --- |
| [Source and projects](source.md) | Markdown, names, scope, manifests and imports |
| [Types and values](values.md) | Scalars, aliases, entities, enums, optional fields and JSON |
| [Rules and collections](rules.md) | Bindings, projections, filters, aggregates and loops |
| [Built-in functions](functions.md) | Conditions, lists, dates, amounts and REST results |
| [HTTP APIs and resources](resources.md) | Standalone contracts, request sources, responses, REST and PostgreSQL |
| [Operations and scenarios](operations.md) | Modules, signatures, calls, branches and implementations |
| [Services and transport](transport.md) | Placement, ownership, HTTP, gRPC and Kafka |

For a single API, start with a named `contract`. For a system of services, define a `module` with operations and attach transport contracts by operation name.

[Command line](../cli.md) · [Compatibility](../compatibility.md) · [Compiler architecture](../architecture.md) · [Project overview](../../README.md)
