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
}

@readonly @tags(["files"]) @http(method: "GET", uri: "/find")
operation Find {
    input := { @required @httpQuery("status") status: __file__ }
    output := { @required label: String }
}
