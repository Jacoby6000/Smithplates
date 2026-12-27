$version: "2.0"
namespace records

use smithplates.codegen.sql#DerivedStruct
use smithplates.codegen.sql#sqlAutoUuid
use smithplates.codegen.sql#sqlDeriveInsert
use smithplates.codegen.sql#sqlDeriveSelectOne
use smithplates.codegen.sql#sqlPrimaryKey
use smithplates.codegen.sql#sqlService
use smithplates.codegen.sql#sqlTable

@sqlTable(name: "items")
structure Item {
    @sqlPrimaryKey
    @sqlAutoUuid
    id: String
    label: String
}

@sqlDeriveInsert(targetTable: "records#Item")
operation Save {
    input: DerivedStruct
    output: Saved
}

structure Saved {
    @required
    id: String
}

@sqlDeriveSelectOne(targetTable: "records#Item")
operation Get {
    input: DerivedStruct
    output: Item
}

@sqlService
service Store {
    version: "1"
    operations: [Save, Get]
}
