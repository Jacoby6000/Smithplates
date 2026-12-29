$version: "2.0"
namespace events

use smithplates.codegen.http#httpService
use smithplates.codegen.http#emptySuccess

@httpService
service Calendar {
    version: "1"
    operations: [
        Search, Summary, ValidateItem, Headers, File, Download, GetColor, GetItem, GetMetadata, FilterItems,
        __Summary__, GetBinding, GetParser, GetEmpty, ReadEmpty, GetPath, FindItem, CreateItem, Read, ReadBytes
    ]
}

list Items { member: String }

@readonly
@tags(["events"])
@http(method: "GET", uri: "/items/{itemValue}")
operation FilterItems {
    input := {
        @required @httpLabel itemValue: String
        @httpQuery("item") encodedItem: Items
    }
    output: SummaryOutput
}

@readonly
@tags(["events"])
@http(method: "GET", uri: "/events", code: 204)
operation Search {
    input := {
        @httpQuery("at")
        dates: HttpDates

        @httpQuery("before")
        deadlines: Deadlines

        @httpQuery("epoch")
        seconds: Epochs

        @httpQuery("time")
        times: Times

        @httpQuery("since")
        @timestampFormat("http-date")
        since: Epoch
    }
}

@readonly
@tags(["events"])
@http(method: "GET", uri: "/summary")
operation Summary {
    output: SummaryOutput
}

structure SummaryOutput { @required count: Integer }

@readonly
@tags(["events"])
@http(method: "GET", uri: "/detail")
operation __Summary__ { output: ClientResponseError }

structure ClientResponseError { @required count: Integer }

@readonly
@tags(["events"])
@http(method: "GET", uri: "/binding")
operation GetBinding { output: ResponseBinding }

structure ResponseBinding { @required count: Integer }

@readonly
@tags(["events"])
@http(method: "GET", uri: "/parser")
operation GetParser { output: parse_client_response }

structure parse_client_response { @required count: Integer }

@readonly
@tags(["events"])
@emptySuccess
@http(method: "GET", uri: "/empty")
operation GetEmpty { output: __empty__ }

@readonly
@tags(["events"])
@http(method: "GET", uri: "/read-empty")
operation ReadEmpty { output: __empty__ }

structure __empty__ { @required count: Integer }

@readonly
@tags(["events"])
@http(method: "GET", uri: "/item")
operation GetItem {
    output: get_item_binding
}

structure get_item_binding { @required count: Integer }

@readonly
@tags(["metadata"])
@http(method: "GET", uri: "/metadata")
operation GetMetadata {
    output: dataclass
}

structure dataclass { @required count: Integer }

@readonly
@tags(["metadata"])
@http(method: "GET", uri: "/path")
operation GetPath { output: paths#__path__ }

@readonly
@tags(["metadata"])
@http(method: "GET", uri: "/files/{item}/{item__}")
operation Read {
    input := {
        @required @httpLabel item: String
        @required @httpLabel item__: String
        @httpQuery("first") _encoded_item: String
        @httpQuery("second") _encoded_item__: String
    }
    output: paths.details#Result
}

@error("client")
@httpError(404)
structure Missing {
    @required key: String
}

@error("server")
@httpError(503)
structure Busy { @required retry: Integer }

union ItemBinding {
    count: Integer
    label: String
}

@readonly
@tags(["events"])
@emptySuccess
@http(method: "GET", uri: "/lookup")
operation ValidateItem {
    output := { @required @httpPayload value: ItemBinding }
    errors: [Missing]
}

@readonly
@tags(["events"])
@emptySuccess
@http(method: "GET", uri: "/find")
operation FindItem {
    output := { @required @httpPayload value: ItemBinding }
    errors: [Missing]
}

@tags(["events"])
@emptySuccess
@http(method: "POST", uri: "/create", code: 201)
operation CreateItem {
    output := { @required @httpPayload value: ItemBinding }
    errors: [Missing]
}

enum id {
    RED = "red"
    BLUE = "blue"
}

@readonly
@tags(["events"])
@http(method: "GET", uri: "/color")
operation GetColor {
    output := { @required @httpPayload value: id }
}

@readonly
@tags(["events"])
@http(method: "GET", uri: "/headers")
operation Headers {
    output := { @httpHeader("ETag") revision: String }
    errors: [Missing, Busy]
}

@readonly
@tags(["events"])
@http(method: "GET", uri: "/bytes")
operation ReadBytes { output: bytes }

structure bytes { @required data: String }

@readonly
@tags(["events"])
@http(method: "GET", uri: "/file")
operation File {
    output := { @required @httpPayload content: Blob }
    errors: [Missing, Busy]
}

@streaming
blob ByteStream

@readonly
@tags(["events"])
@http(method: "GET", uri: "/download")
operation Download {
    output := { @required @httpPayload content: ByteStream }
    errors: [Missing, Busy]
}

@timestampFormat("epoch-seconds")
timestamp Epoch

@timestampFormat("http-date")
timestamp Deadline

list HttpDates {
    @timestampFormat("http-date")
    member: Epoch
}

list Deadlines { member: Deadline }
list Epochs { member: Epoch }
list Times { member: Timestamp }
