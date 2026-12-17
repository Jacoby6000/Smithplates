$version: "2.0"
namespace example

use smithplates.codegen.http#httpService
use smithplates.codegen.http#httpStaticHeader
use smithplates.codegen.http#signedBy

@httpService
service TransferApi {
    version: "1"
    operations: [ByHeader, ByQuery, ByLabel, SignedBytes, Greedy, EchoJson, EchoBytes, Upload, Download]
}

structure Notice {
    @required
    @jsonName("event-name")
    @length(min: 2)
    name: String
    child: Inner
}

structure Inner {
    @required value: String
}

structure Receipt {
    @required accepted: Boolean
}

@tags(["files"])
@http(method: "POST", uri: "/header", code: 200)
operation ByHeader {
    input := {
        @required @httpHeader("X-Signature") @length(min: 5) signature: String
        @required @httpPayload @signedBy("signature") body: Notice
    }
    output: Receipt
}

@tags(["files"])
@http(method: "POST", uri: "/query", code: 200)
operation ByQuery {
    input := {
        @required @httpQuery("sig") signature: String
        @required @httpPayload @signedBy("signature") body: Notice
    }
    output: Receipt
}

@tags(["files"])
@http(method: "POST", uri: "/label/{signature}", code: 200)
operation ByLabel {
    input := {
        @required @httpLabel signature: String
        @required @httpPayload @signedBy("signature") body: Notice
    }
    output: Receipt
}

@mediaType("application/json")
blob JsonBytes

@tags(["files"])
@http(method: "POST", uri: "/signed", code: 200)
operation SignedBytes {
    input := {
        @required @httpHeader("X-Proof") headers: String
        @required @httpPayload @signedBy("headers") services: Blob
    }
    output: Receipt
}

@tags(["files"])
@http(method: "POST", uri: "/greedy/{services+}", code: 200)
operation Greedy {
    input := {
        @required @httpLabel services: String
        @required @httpPayload @signedBy("services") body: Blob
    }
    output: Receipt
}

@tags(["raw"])
@http(method: "POST", uri: "/json", code: 200)
operation EchoJson {
    input := { @length(min: 1) @httpPayload requestUrl: JsonBytes }
    output := { @required @httpPayload body: JsonBytes }
}

@tags(["files"])
@http(method: "POST", uri: "/bytes", code: 200)
operation EchoBytes {
    input := { @required @httpPayload body: Blob }
    output := @httpStaticHeader(name: "X-Version", value: "1") {
        @required @httpPayload body: Blob
    }
}

@streaming
blob ByteStream

@tags(["files"])
@http(method: "POST", uri: "/upload", code: 200)
operation Upload {
    input := { @httpPayload @length(min: 1, max: 64) body: ByteStream }
    output: Receipt
}

@tags(["files"])
@readonly
@http(method: "GET", uri: "/download", code: 200)
operation Download {
    output := @httpStaticHeader(name: "cOnTeNt-TyPe", value: "application/custom") {
        @required @httpPayload body: ByteStream
    }
}
