$version: "2.0"
namespace sample

use smithplates.codegen.http#httpService

@httpService
service Files {
    version: "1"
    operations: [Read, GetName]
}

@readonly @tags(["files"]) @http(method: "GET", uri: "/files")
operation Read { output: __file__ }

structure __file__ { other: Model__file__ }
structure Model__file__ { @required label: String }

@readonly @tags(["metadata"]) @http(method: "GET", uri: "/name")
operation GetName { output: __name__ }

structure __name__ { @required count: Integer }

@httpService
service Choices {
    version: "1"
    operations: [GetChoice]
}

@readonly @tags(["choices"]) @http(method: "GET", uri: "/choice")
operation GetChoice {
    output := { @required @httpPayload value: id }
}

union id {
    label: String
    count: Integer
}
