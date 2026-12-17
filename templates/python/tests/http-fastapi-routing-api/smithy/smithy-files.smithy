$version: "2.0"
namespace example

use smithplates.codegen.http#httpService
use smithplates.codegen.http#httpStaticHeader
use smithplates.codegen.http#nativeResponses
use smithplates.codegen.http#optionalRouteGroups

@httpService
@optionalRouteGroups
@nativeResponses
service ResourcesApi {
    version: "1"
    operations: [Download, ReadStream, Describe]
}

@tags(["files"])
@readonly
@http(method: "GET", uri: "/download", code: 200)
operation Download {
    output := @httpStaticHeader(name: "X-Default", value: "bound") {
        @required @httpPayload body: Blob
    }
}

@streaming
blob ByteStream

@tags(["files"])
@readonly
@http(method: "GET", uri: "/stream", code: 200)
operation ReadStream {
    output := { @required @httpPayload body: ByteStream }
}

@tags(["catalog"])
@readonly
@http(method: "GET", uri: "/metadata", code: 200)
operation Describe {
    output: Metadata
}

structure Metadata {
    @required name: String
}
