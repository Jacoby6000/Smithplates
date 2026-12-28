$version: "2.0"
namespace example

use smithplates.codegen.sql#DerivedStruct
use smithplates.codegen.sql#sqlAutoUuid
use smithplates.codegen.sql#sqlColumn
use smithplates.codegen.sql#sqlDeriveInsert
use smithplates.codegen.sql#sqlDeriveSelectOne
use smithplates.codegen.sql#sqlDeriveUpdate
use smithplates.codegen.sql#sqlForeignKey
use smithplates.codegen.sql#sqlJson
use smithplates.codegen.sql#sqlPrimaryKey
use smithplates.codegen.sql#sqlService
use smithplates.codegen.sql#sqlTable
use smithplates.codegen.sql#sqlUniqueIndex
use smithplates.codegen.sql#sqlUuid

@sqlUuid
string AccountId

@sqlUuid
string ContactId

list Contacts {
    member: ContactId
}

@sqlTable(name: "accounts")
structure Account {
    @sqlPrimaryKey
    @sqlAutoUuid
    @sqlColumn(name: "pk")
    id: AccountId

    @sqlForeignKey(references: "example#Account", column: "pk")
    parent: String

    @required
    @sqlUniqueIndex
    @sqlUuid
    token: String

    @required
    @sqlJson
    contacts: Contacts

    external_id: String
}

@sqlDeriveInsert(targetTable: "example#Account")
operation CreateAccount {
    input: DerivedStruct
    output: Created
}

structure Created {
    @required
    id: String
}

@sqlDeriveSelectOne(targetTable: "example#Account")
operation GetAccount {
    input: DerivedStruct
    output: Account
}

@sqlDeriveUpdate(targetTable: "example#Account")
operation UpdateAccount {
    input: DerivedStruct
    output: Updated
}

structure Updated {
    @required
    updated: Boolean
}

@sqlService
service AccountRepository {
    version: "1"
    operations: [CreateAccount, GetAccount, UpdateAccount]
}
