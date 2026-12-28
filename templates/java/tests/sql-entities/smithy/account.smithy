$version: "2"
namespace example.accounts

use smithplates.codegen.sql#sqlAutoUuid
use smithplates.codegen.sql#sqlColumn
use smithplates.codegen.sql#sqlCreatedTimestamp
use smithplates.codegen.sql#sqlForeignKey
use smithplates.codegen.sql#sqlIndex
use smithplates.codegen.sql#sqlJson
use smithplates.codegen.sql#sqlPrimaryKey
use smithplates.codegen.sql#sqlTable
use smithplates.codegen.sql#sqlUpdatedTimestamp
use smithplates.codegen.sql#sqlVarchar

@sqlVarchar(maxLength: 80)
string Label

enum Status {
    NEW = "new-account"
    ACTIVE
}

intEnum Tier {
    NORMAL = 10
    PREMIUM = 40000
}

structure Preferences {
    theme: String
}

@sqlTable(name: "accounts")
structure Account {
    @sqlPrimaryKey
    @sqlAutoUuid
    @sqlColumn(name: "account_id")
    id: String

    @required
    @sqlIndex(name: "account_label_idx")
    label: Label

    @sqlForeignKey(references: "example.accounts#Account")
    sponsor: String

    status: Status
    tier: Tier
    metadata: Document
    jakarta: String

    @sqlJson
    preferences: Preferences

    @sqlCreatedTimestamp
    created: Timestamp

    @sqlUpdatedTimestamp
    @timestampFormat("epoch-seconds")
    updated: Timestamp
}
