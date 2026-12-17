$version: "2.0"
namespace example

use smithplates.codegen.http#httpService
use smithplates.codegen.http#httpStaticHeader
use smithplates.codegen.http#signedBy

@httpService
service TransferApi {
    version: "1"
    operations: [Legacy, ByHeader, ByQuery, ByLabel, SignedText, SignedBytes, Greedy, Store, EchoJson, EchoBytes, Upload, OptionalUpload, Download]
}

@tags(["files"])
@readonly
@http(method: "GET", uri: "/legacy", code: 200)
operation Legacy {
    input := { @required @httpHeader("X-Quote") quote: String }
    output: Receipt
}

structure Notice {
    @required
    @jsonName("event-name")
    @length(min: 2)
    name: String
    child: Inner
    next: Notice
}

structure Inner {
    @required value: String
    child: Inner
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
@http(method: "POST", uri: "/text", code: 200)
operation SignedText {
    input := {
        @required @httpHeader("X-Proof") proof: String
        @required @httpPayload @signedBy("proof") @length(min: 2) @default("hello") body: String
    }
    output: Receipt
}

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
    input := { @required @httpPayload self: Blob }
    output := @httpStaticHeader(name: "X-Version", value: "1") {
        @required @httpPayload body: Blob
    }
}

@streaming
blob ByteStream

@error("client")
@httpError(409)
structure Failure {
    @required message: String
}

@tags(["files"])
@http(method: "POST", uri: "/store/{quote+}", code: 200)
operation Store {
    input := {
        @required @httpLabel quote: String
        @required @httpHeader("X-Proof") str: String
        @required @httpQuery("mode") urlencode: String
        @required @httpPayload @signedBy("str") bytes: Blob
    }
    output := { @required @httpPayload body: Blob }
    errors: [Failure]
}

@tags(["files"])
@http(method: "POST", uri: "/upload/{key+}", code: 200)
operation Upload {
    input := {
        @required @httpLabel key: String
        @required @httpPayload @length(min: 1, max: 64) body: ByteStream
    }
    output: Receipt
}

@tags(["files"])
@http(method: "POST", uri: "/optional-upload", code: 200)
operation OptionalUpload {
    input := { @default("") @httpPayload @length(max: 64) body: ByteStream }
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
