$version: "2.0"

namespace example

use smithplates.codegen.http#httpService
use smithplates.codegen.http#modelPolicy
use smithplates.codegen.http#omitUnset
use smithplates.codegen.sql#sqlService
use smithplates.codegen.sql#sqlTable
use smithplates.codegen.sql#sqlPrimaryKey
use smithy.api#String
use smithy.api#http
use smithy.api#readonly
use smithy.api#tags

@httpService
@sqlService
service Inventory {
    version: "1"
    operations: [Read]
}

@readonly
@tags(["items"])
@omitUnset
@http(method: "GET", uri: "/item", code: 200)
operation Read {
    output: Item
}

@modelPolicy(strictTypes: true)
@sqlTable(name: "items")
structure Item {
    @required
    @sqlPrimaryKey
    title: String
}
