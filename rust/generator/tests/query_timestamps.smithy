$version: "2.0"
namespace events

use smithplates.codegen.http#httpService

@httpService
service Calendar {
    version: "1"
    operations: [Search, Summary]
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
    output := { @required count: Integer }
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
