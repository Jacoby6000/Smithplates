$version: "2.0"
namespace checks

@smithplates.codegen.http#httpService
structure WrongTarget {}

@smithplates.codegen.sql#sqlVarchar(maxLength: "foo")
string WrongLength

@smithplates.codegen.http#httpCookieAuth(name: "invalid cookie")
service BadCookie { version: "1" }

@smithplates.codegen.sql#sqlManualMigration(version: 2, sqlite: {up: "DROP TABLE old;"})
structure MissingTables {}
