$version: "2.0"
namespace filters

use smithplates.codegen.http#httpService

@httpService
service Search {
    version: "1"
    operations: [Find]
}

enum __file__ {
    OPEN = "open"
    CLOSED = "closed"
}

@readonly @tags(["files"]) @http(method: "GET", uri: "/find")
operation Find {
    input := {
        @httpQuery("status") status: __file__ = "closed"
    }
    output := { @required label: String }
}
