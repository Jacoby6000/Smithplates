$version: "2.0"
namespace fixture.db

use smithplates.codegen.sql#DerivedStruct
use smithplates.codegen.sql#sqlAutoIncrement
use smithplates.codegen.sql#sqlDeriveInsert
use smithplates.codegen.sql#sqlDeriveSelectOne
use smithplates.codegen.sql#sqlPrimaryKey
use smithplates.codegen.sql#sqlService
use smithplates.codegen.sql#sqlTable

@sqlService
service RecordRepository {
    version: "1"
    operations: [CreateRecord, ReadRecord]
}

@sqlTable(name: "records")
structure Record {
    @sqlPrimaryKey
    @sqlAutoIncrement
    id: Integer

    @required
    value: String
}

@sqlDeriveInsert(targetTable: "fixture.db#Record")
operation CreateRecord {
    input: DerivedStruct
    output: CreateRecordOutput
}

structure CreateRecordOutput {
    @required
    id: Integer
}

@sqlDeriveSelectOne(targetTable: "fixture.db#Record")
operation ReadRecord {
    input: DerivedStruct
    output: Record
}
