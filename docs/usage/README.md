# Usage

Guides for **consuming** Smithplates plugins in your Smithy project.

## Which guide do I open?

| I want to… | Open |
|------------|------|
| Add the plugin and generate something on day one | [Getting started](getting-started.md) |
| Generate from a projected model in a separate process | [Smithy `run` command](run.md) |
| Look up a `smithy-build.json` setting | [Configuration](configuration.md) |
| Model SQL tables / repositories / migrations | [SQL plugin](sql-plugin.md) |
| Trace Python requests and measure service and repository activity | [Python OpenTelemetry](python-opentelemetry.md) |
| Model HTTP APIs, clients, or WebSockets | [HTTP plugin](http-plugin.md) ([WebSockets](http-plugin.md#websockets)) |
| Flatten a request body with `@nestedProperties` | [HTTP plugin — Nested payload bodies](http-plugin.md#nested-payload-bodies) |
| Extend or replace generated files | [Custom templates](custom-templates.md) |
| Export OpenAPI alongside Smithplates | [OpenAPI](openapi.md) |
| Copy a working full-stack layout | [Examples](examples.md) |
| Know what is *not* supported yet | [Limitations](limitations.md) / [Common pitfalls](getting-started.md#common-pitfalls) |
| Upgrade from an older plugin version | [Changelog](../../CHANGELOG.md) |

## Start here

| Document | Topic |
|----------|-------|
| [Getting started](getting-started.md) | Minimal consumer path from Maven coordinate to generated output |
| [Configuration](configuration.md) | Canonical `smithplates` settings for SQL, HTTP, output roots, dialects, language targets, and templates |
| [Examples](examples.md) | Python full-stack petstore and TypeScript HTTP client reference |
| [Changelog](../../CHANGELOG.md) | Release history and migration notes since v0.2.5 |

## Feature guides

| Document | Topic |
|----------|-------|
| [SQL plugin](sql-plugin.md) | SQL traits, generated repositories, migration services, transactions, and Python DB behavior |
| [HTTP plugin](http-plugin.md) | `@httpService`, FastAPI output, [WebSockets](http-plugin.md#websockets) (`@websocket`), Python and TypeScript clients, route groups, and problem details |
| [OpenAPI](openapi.md) | Smithplates HTTP projection transforms and OpenAPI Generator coordination |
| [Custom templates](custom-templates.md) | Bundled templates, custom `templateDirectory`, the `outputs.json` output deck, and template validation |
| [Limitations](limitations.md) | Current support boundaries and roadmap distinctions |

## Deep reference

| Document | Topic |
|----------|-------|
| [Integration](integration.md) | Combined SQL + HTTP walkthrough, OpenAPI coordination, and HTTP/SQL namespace separation (settings matrix lives in [Configuration](configuration.md)) |

Trait tables, Scalate SSP template context, and SPI details:

→ [`modules/smithplates-plugin/README.md`](../../modules/smithplates-plugin/README.md)
