$version: "2"
namespace example.profiles

use smithplates.codegen.sql#sqlAutoIncrement
use smithplates.codegen.sql#sqlColumn
use smithplates.codegen.sql#sqlForeignKey
use smithplates.codegen.sql#sqlPrimaryKey
use smithplates.codegen.sql#sqlTable
use smithplates.codegen.sql#sqlUniqueIndex
use smithplates.codegen.sql#sqlUuid

@sqlTable(name: "profiles")
structure Profile {
    @sqlPrimaryKey
    @sqlAutoIncrement
    id: Integer

    @required
    @sqlForeignKey(references: "example.accounts#Account")
    @sqlColumn(name: "owner_id")
    @sqlUniqueIndex
    owner: String
}

@sqlTable(name: "memberships")
structure Membership {
    @sqlPrimaryKey
    @sqlForeignKey(references: "example.accounts#Account", column: "account_id")
    account: String

    @sqlPrimaryKey
    @sqlUuid
    organization: String
}
