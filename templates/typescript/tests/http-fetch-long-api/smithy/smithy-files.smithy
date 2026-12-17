$version: "2.0"
namespace example

use smithplates.codegen.http#httpService

@httpService
service RecordsApi {
    version: "1"
    operations: [UpdateRecord, InspectRecord]
}

@tags(["records"])
@http(method: "POST", uri: "/records/{recordId}")
operation UpdateRecord {
    input: UpdateRecordInput
    output: RecordPage
}

structure UpdateRecordInput {
    @httpHeader("X-Offset")
    offset: Offset

    @required
    @httpLabel
    recordId: Long

    @httpQuery("after")
    after: Offsets

    @required
    @httpPayload
    details: RecordPage
}

@tags(["records"])
@http(method: "GET", uri: "/records")
operation InspectRecord {
    output: RecordPage
    errors: [RecordConflict]
}

@httpError(409)
@error("client")
structure RecordConflict {
    conflicts: Records
}

long Offset

list Offsets {
    member: Offset
}

list Records {
    member: RecordEntry
}

@sparse
map OffsetIndex {
    key: String
    value: Offset
}

union RecordState {
    @jsonName("current_offset")
    current: Offset
    pending: String
}

structure RecordEntry {
    position: Offset
    @jsonName("previous_position")
    previous: Long
    index: OffsetIndex
    state: RecordState
    document: Document
    measure: Double
}

structure RecordPage {
    records: Records
    @httpHeader("X-Current-Offset")
    currentOffset: Offset
}
