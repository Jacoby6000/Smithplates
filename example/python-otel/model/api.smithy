$version: "2.0"
namespace fixture.api

use smithplates.codegen.http#httpService
use smithplates.codegen.http#signedBy
use smithplates.codegen.http#websocket

@httpService
@httpBearerAuth
@auth([httpBearerAuth])
service Transfers {
    version: "1"
    operations: [Receive, ReceiveQuery, Store, Fetch, Export]
}

@mediaType("application/json")
blob RawEvent

@streaming
blob Contents

@tags(["files"])
@http(method: "POST", uri: "/events")
operation Receive {
    input := {
        @required @httpHeader("X-Signature") auth: String
        @required @httpPayload @signedBy("auth") body: RawEvent
    }
    output := { @required @httpPayload body: RawEvent }
}

list Formats { member: String }

@tags(["files"])
@http(method: "POST", uri: "/query-events")
operation ReceiveQuery {
    input := {
        @required @httpQuery("sig") auth: String
        @httpQuery("format") formats: Formats
        @required @httpPayload @signedBy("auth") body: RawEvent
    }
    output := { @required @httpPayload body: RawEvent }
}

@tags(["files"])
@http(method: "POST", uri: "/contents")
operation Store {
    input := { @required @httpPayload @length(max: 64) auth: Contents }
    output: Item
}

@readonly
@tags(["files"])
@http(method: "GET", uri: "/contents")
operation Fetch {
    input := {
        @httpQuery("format") request: Formats
        @httpQuery("source") services: String
        @httpQuery("verify") getAuthVerifier: String
        @httpQuery("check") authenticateRequiredRequest: String
    }
    output := { @required @httpPayload body: Contents }
}

@tags(["files"])
@http(method: "POST", uri: "/export")
operation Export {
    input := { @httpPayload request: RawEvent }
    output := { @required @httpPayload body: Contents }
}

@httpService
@httpBearerAuth
@auth([httpBearerAuth])
service Gateway {
    version: "1"
    operations: [LookupItem, ItemEvents, PrivateEvents, OptionalEvents]
}

@httpService
service Backend {
    version: "1"
    operations: [GetRecord]
}

@tags(["items"])
@http(method: "POST", uri: "/items/{id}", code: 200)
operation LookupItem {
    input: LookupItemInput
    output: Item
    errors: [MissingItem, Unavailable]
}

structure LookupItemInput {
    @required
    @httpLabel
    id: Integer

    @required
    value: String
}

@tags(["records"])
@readonly
@http(method: "GET", uri: "/records/{id}", code: 200)
operation GetRecord {
    input: GetRecordInput
    output: Item
    errors: [MissingItem, Unavailable]
}

structure GetRecordInput {
    @required
    @httpLabel
    id: Integer
}

structure Item {
    @required
    value: String
}

@error("client")
@httpError(404)
structure MissingItem {
    @required
    message: String
}

@error("server")
@httpError(503)
structure Unavailable {
    @required
    message: String
}

@tags(["items"])
@suppress(["HttpMethodSemantics"])
@http(method: "GET", uri: "/private/{id}", code: 200)
@websocket
operation PrivateEvents {
    input: ItemEventsInput
    output: _AUTH
}

// Exercise auth name collisions in both generated WebSocket modules.
structure _AUTH {
    @required
    value: String
}

structure OPERATION_AUTH_BINDINGS {
    @required
    value: String
}

@optionalAuth
@tags(["items"])
@suppress(["HttpMethodSemantics"])
@http(method: "GET", uri: "/optional/{id}", code: 200)
@websocket
operation OptionalEvents {
    input: ItemEventsInput
    output: OPERATION_AUTH_BINDINGS
}

@auth([])
@tags(["items"])
@suppress(["HttpMethodSemantics"])
@http(method: "GET", uri: "/events/{id}", code: 200)
@websocket
operation ItemEvents {
    input: ItemEventsInput
    output: Item
}

structure ItemEventsInput {
    @required
    @httpLabel
    id: String

    @required
    value: String
}
