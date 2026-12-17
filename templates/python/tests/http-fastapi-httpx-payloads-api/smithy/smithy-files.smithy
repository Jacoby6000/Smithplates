$version: "2.0"
namespace example

use smithplates.codegen.http#httpService
use smithplates.codegen.http#modelPolicy
use smithplates.codegen.http#httpStaticHeader
use smithplates.codegen.http#signedBy

@httpService
service TransferApi {
    version: "1"
    operations: [
        Legacy, QueryPairs, ByHeader, ByQuery, ByLabel, SignedText, SignedGreeting, SignedCode,
        SignedFlag, SignedCount, SignedRatio, SignedAmount, SignedNames, SignedPairs, SignedDocument,
        Bytes, SignedBytes, Greedy, Store, EchoJson, EchoBytes, Upload, OptionalUpload, Download
    ]
}

@tags(["files"])
@http(method: "POST", uri: "/bounded", code: 200)
operation Bytes {
    input := { @required @httpPayload @length(min: 2) body: Blob }
    output: Receipt
}

@tags(["files"])
@readonly
@http(method: "GET", uri: "/legacy", code: 200)
operation Legacy {
    input := { @required @httpHeader("X-Quote") quote: String }
    output: Receipt
}

@tags(["files"])
@readonly
@http(method: "GET", uri: "/pairs", code: 200)
operation QueryPairs {
    input := {
        @required @httpQuery("a\"b") key: String
        @required @httpQuery("c\"d") values: Names
    }
    output: Receipt
}

document Detail
list Details { member: Detail }
map Groups { key: String, value: Details }

@modelPolicy(unknownFields: "allow")
structure Notice {
    @required
    @jsonName("event-name")
    @length(min: 2)
    name: String
    details: Document
    groups: Groups
    entry: Entry
    entries: EntryGroups
    child: Inner
    next: Notice
}

map EntryGroups { key: String, value: Entries }
list Entries { member: Entry }

@modelPolicy(unknownFields: "allow")
structure Entry {
    @required @jsonName("entry-data") data: Document
    @default(1) version: Integer
    @default([]) @jsonName("entry-names") names: Names
    @jsonName("note") memo: String
    @default({}) pairs: Pairs
}

@modelPolicy(unknownFields: "allow")
structure Inner {
    @required value: String
    child: Inner
    amounts: Amounts
    ratio: Float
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
        @required @httpQuery("s\"ig") signature: String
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
    output: Notice
}

@mediaType("application/json")
blob JsonBytes

enum Greeting {
    HELLO = "hello"
    BYE = "bye"
}

intEnum Code {
    ZERO = 0
    ONE = 1
}

@tags(["files"])
@http(method: "POST", uri: "/greeting", code: 200)
operation SignedGreeting {
    input := {
        @required @httpHeader("X-Proof") proof: String
        @required @httpPayload @signedBy("proof") @default("hello") body: Greeting
    }
    output: Receipt
}

@tags(["files"])
@http(method: "POST", uri: "/code", code: 200)
operation SignedCode {
    input := {
        @required @httpHeader("X-Proof") proof: String
        @required @httpPayload @signedBy("proof") @default(0) body: Code
    }
    output: Receipt
}

@tags(["files"])
@http(method: "POST", uri: "/flag", code: 200)
operation SignedFlag {
    input := {
        @required @httpHeader("X-Proof") proof: String
        @required @httpPayload @signedBy("proof") @default(false) body: Boolean
    }
    output: Receipt
}

@tags(["files"])
@http(method: "POST", uri: "/count", code: 200)
operation SignedCount {
    input := {
        @required @httpHeader("X-Proof") proof: String
        @required @httpPayload @signedBy("proof") @default(0) body: Integer
    }
    output: Receipt
}

@tags(["files"])
@http(method: "POST", uri: "/ratio", code: 200)
operation SignedRatio {
    input := {
        @required @httpHeader("X-Proof") proof: String
        @required @httpPayload @signedBy("proof") @default(0) body: Double
    }
    output: Receipt
}

@range(max: 1)
bigDecimal Amount
list Amounts { member: Amount }

@tags(["files"])
@http(method: "POST", uri: "/amount", code: 200)
operation SignedAmount {
    input := {
        @required @httpHeader("X-Proof") proof: String
        @required @httpPayload @signedBy("proof") body: Amount
    }
    output: Receipt
}

list Names { member: String }
map Pairs { key: String, value: String }

@tags(["files"])
@http(method: "POST", uri: "/document", code: 200)
operation SignedDocument {
    input := {
        @required @httpHeader("X-Proof") proof: String
        @required @httpPayload @signedBy("proof") body: Document
    }
    output: Receipt
}

@tags(["files"])
@http(method: "POST", uri: "/names", code: 200)
operation SignedNames {
    input := {
        @required @httpHeader("X-Proof") proof: String
        @required @httpPayload @signedBy("proof") @default([]) body: Names
    }
    output: Receipt
}

@tags(["files"])
@http(method: "POST", uri: "/pairs", code: 200)
operation SignedPairs {
    input := {
        @required @httpHeader("X-Proof") proof: String
        @required @httpPayload @signedBy("proof") @default({}) body: Pairs
    }
    output: Receipt
}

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
        @required @httpQuery("mode") mode: String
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
    input := { @httpQuery("format") formats: Names }
    output := @httpStaticHeader(name: "cOnTeNt-TyPe", value: "application/custom") {
        @required @httpPayload body: ByteStream
    }
}
