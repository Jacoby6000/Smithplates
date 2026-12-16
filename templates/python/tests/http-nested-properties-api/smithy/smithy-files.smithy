$version: "2.0"

namespace example

use smithy.api#http
use smithy.api#httpPayload
use smithy.api#nestedProperties
use smithy.api#readonly
use smithy.api#tags
use smithplates.codegen.http#httpService

/// Golden case: @nestedProperties on @httpPayload members flattens the payload
/// target's fields to the document root for both request bodies and response bodies.
@httpService
service WidgetApi {
    version: "1"
    operations: [CreateWidget, GetWidget, GetResult, EchoResult]
}

@tags(["widgets"])
@readonly
@http(method: "GET", uri: "/result", code: 200)
operation GetResult {
    output: _SmithplatesRequest
}

@tags(["widgets"])
@http(method: "POST", uri: "/result", code: 200)
operation EchoResult {
    input: _SmithplatesRequest
    output: _SmithplatesRequest
}

structure _SmithplatesRequest {
    @range(min: 1)
    result: Integer
    child: _SmithplatesRequest
}

union WidgetSource {
    previous: _SmithplatesRequest
    name: String
}

@tags(["widgets"])
@http(method: "POST", uri: "/widgets", code: 201)
operation CreateWidget {
    input: CreateWidgetInput
    output: CreateWidgetOutput
}

@tags(["widgets"])
@readonly
@http(method: "GET", uri: "/widgets/{widgetId}", code: 200)
operation GetWidget {
    input: GetWidgetInput
    output: GetWidgetOutput
}

structure CreateWidgetInput {
    @nestedProperties
    @httpPayload
    @required
    body: WidgetCreateRequest
}

structure CreateWidgetOutput {
    @nestedProperties
    @httpPayload
    @required
    body: WidgetSummary
}

structure GetWidgetInput {
    @required
    @httpLabel
    widgetId: String
}

structure GetWidgetOutput {
    @nestedProperties
    @httpPayload
    @required
    body: WidgetSummary
}

structure WidgetCreateRequest {
    source: WidgetSource

    @required
    name: String

    @required
    description: String
}

structure WidgetSummary {
    @required
    widgetId: String

    @required
    name: String

    @required
    description: String
}
