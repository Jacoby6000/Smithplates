$version: "2.0"

namespace example

use smithplates.codegen.sql#sqlPrimaryKey
use smithplates.codegen.sql#sqlService
use smithplates.codegen.sql#sqlTable
use smithy.api#String
use smithy.api#required

@sqlService
service Inventory {
    version: "1"
    operations: [Read]
}

operation Read {
    output: Item
}

@sqlTable(name: "items")
structure Item {
    @required
    @sqlPrimaryKey
    title: String
}
